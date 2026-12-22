//! A full-screen four-sample pass can monopolise the graphics queue on a
//! software adapter. Split it into cancellable strips and swap only complete
//! images. The camera, tissue phase and pixel footprint stay fixed per job.
use super::super::atlas::annotations::Anchor;
use super::super::gpu;
use crate::perf;
use rune::{El, ElementShader, Pixels, ShaderSpec, Tx, el};
use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, VecDeque},
    rc::Rc,
};
use wasm_bindgen_futures::spawn_local;
use wasm_bindgen::{JsCast, JsValue, prelude::*};
use js_sys::{Array, Float32Array, Uint8Array};
use web_sys::DedicatedWorkerGlobalScope;
use wgpu::*;

const CAPACITY: u32 = 256 * 1024;
type Params = [[f32; 4]; 16];
#[derive(Clone, Copy, PartialEq)]
struct Shot {
    shader: u64,
    params: Params,
    chain: &'static str,
    scene: u8,
}
impl Shot {
    fn same_camera(mut self, other: Self) -> bool {
        // Time, highlighting and the annotation alpha flag can change without moving.
        self.params[0][1] = other.params[0][1];
        self.params[1][1] = other.params[1][1];
        self.params[1][2] = other.params[1][2];
        self.params[9][2] = other.params[9][2];
        // Slots 39 to 54: heartbeat and breathing.
        self.params[9][3] = other.params[9][3];
        self.params[10..14].copy_from_slice(&other.params[10..14]);
        self == other
    }
    fn labels(self) -> bool {
        self.params[9][2] > 0.5
    }
}
#[derive(Clone, Copy, Debug)]
struct ProbePoint {
    id: usize,
    point: [f32; 3],
    area: u32,
    run: u32,
}
#[derive(Default)]
struct Display {
    requested: Option<Shot>,
    shown: Option<Shot>,
    image: Pixels,
    tiled: bool,
    failed: Option<u64>,
    busy: bool,
    dirty: bool,
    renderer: Option<Renderer>,
    anchors: Vec<Anchor>,
    points: Vec<ProbePoint>,
    points_chain: Option<&'static str>,
    points_scene: Option<u8>,
    anchor_busy: bool,
    anchor_tried: Option<(&'static str, u8)>,
    progress: Option<f32>,
    /// When the current frame/probe job started; the bar only appears after a
    /// short wait so fast frames do not flash it.
    progress_at: f64,
    /// The job only refreshes an already-shown camera (animation/highlight); no bar.
    refresh: bool,
    /// Worker scene frames report no intermediate progress; advance gently by time.
    worker: bool,
    // When switching from an already sharp Rune layer, retain its cached
    // uniforms until the first complete frame with material IDs arrives.
    direct: Option<ElementShader>,
}
thread_local! {
    static DISPLAY:RefCell<Display>=RefCell::default();
    static GENERATION:Cell<u64>=const {Cell::new(0)};
    static ANCHOR_GPU: RefCell<Option<AnchorGpu>> = const { RefCell::new(None) };
    static ANCHOR_EPOCH: Cell<u64> = const { Cell::new(0) };
    static ANCHOR_ACTIVE: Cell<bool> = const { Cell::new(false) };
    static SLOW: Cell<bool> = const { Cell::new(false) };
    static CLIENT_STATE: Cell<u8> = const { Cell::new(0) };
    static CLIENT_AT: Cell<f64> = const { Cell::new(0.) };
    static NEXT_JOB: Cell<u32> = const { Cell::new(1) };
    static FRAME_META: RefCell<Option<FrameMeta>> = const { RefCell::new(None) };
    static FRAME_QUEUED: RefCell<Option<FrameJob>> = const { RefCell::new(None) };
    static PROBE_META: RefCell<Option<ProbeMeta>> = const { RefCell::new(None) };
    static PROBE_QUEUED: RefCell<Option<ProbeJob>> = const { RefCell::new(None) };
    static WORK_LEVEL: Cell<u8> = const { Cell::new(0) };
    static WORK_SLOW: Cell<bool> = const { Cell::new(false) };
    static WORK_FAST: Cell<u8> = const { Cell::new(0) };
    static WORK_PROBE_AT: Cell<f64> = const { Cell::new(0.) };
}
fn slow_adapter() -> bool { gpu::software() || SLOW.get() }
fn software_adapter() -> bool { gpu::software() }
/// True when the active adapter is a software fallback or measured slow.
pub(in crate::body) fn slow_mode() -> bool { slow_adapter() }
/// Dynamic animation gate for the background scene renderer. When frames miss
/// the budget, freeze automatic animation; periodically allow one probe frame
/// so performance can recover automatically.
pub(in crate::body) fn animation_ok() -> bool {
    if gpu::software() { return false; }
    // Window fallback has no worker frame observer: use the measured slow
    // adapter/strip flags and presentation pace to hold the sharp frame instead
    // of letting the guide clock keep advancing on slow hardware.
    if CLIENT_STATE.get() == 3 && (SLOW.get() || super::super::quality::presentation_slow()) {
        return false;
    }
    if !WORK_SLOW.get() { return true; }
    let now = perf::now();
    if now >= WORK_PROBE_AT.get() {
        WORK_PROBE_AT.set(now + 4000.);
        true
    } else { false }
}
/// Last complete scene image, used to hold the stage during a camera transition
/// instead of compiling/running the heavy scene shader on Rune's window device.
pub(in crate::body) fn still(w: f32, h: f32) -> Option<El> {
    DISPLAY.with_borrow(|d| {
        d.shown.map(|_| el().absolute(0., 0.).size(w, h).pixels(&d.image))
    })
}
/// True when the shared background worker owns guide-scene rendering (including
/// while the body worker is still starting). Only a failed worker uses window fallback.
pub(in crate::body) fn worker_renderer() -> bool { scene_worker_mode() }
fn send_worker_cancel(id: u32) {
    if CLIENT_STATE.get() != 2 { return; }
    let msg = Array::new();
    msg.push(&JsValue::from("scene"));
    msg.push(&JsValue::from(0u32));
    msg.push(&JsValue::from(id));
    let _ = gpu::shared_post(&msg);
}

pub(in crate::body) fn cancel() {
    DISPLAY.with_borrow_mut(|d| {
        if d.requested.take().is_some() {
            GENERATION.set(GENERATION.get().wrapping_add(1));
            d.direct = None;
        }
    });
}
/// Leaving the ladder invalidates anchors and cancels any in-flight frame/probe.
pub(in crate::body) fn clear() {
    ANCHOR_EPOCH.set(ANCHOR_EPOCH.get().wrapping_add(1));
    if let Some(meta) = FRAME_META.with(|m| m.borrow_mut().take()) { send_worker_cancel(meta.id); }
    if let Some(meta) = PROBE_META.with(|m| m.borrow_mut().take()) { send_worker_cancel(meta.id); }
    FRAME_QUEUED.with(|q| *q.borrow_mut() = None);
    PROBE_QUEUED.with(|q| *q.borrow_mut() = None);
    ANCHOR_ACTIVE.set(false);
    GENERATION.set(GENERATION.get().wrapping_add(1));
    DISPLAY.with_borrow_mut(|d| {
        d.anchors.clear();
        d.points.clear();
        d.points_chain = None;
        d.points_scene = None;
        d.anchor_busy = false;
        d.anchor_tried = None;
        d.progress = None;
        d.progress_at = 0.;
        d.refresh = false;
        d.worker = false;
        d.busy = false;
        d.requested = None;
        d.shown = None;
        d.direct = None;
        d.tiled = false;
    });
}
/// Cadence for waking the UI while tiles/anchors are in flight. On a software
/// adapter full UI redraws share the graphics queue with every strip, so poll
/// progress less often; pointer input still redraws immediately.
pub(in crate::body) fn wake_ms() -> u64 { if gpu::software() { 800 } else { 24 } }
/// Short render bar fraction while a scene frame or anchor pass is preparing.
pub(in crate::body) fn progress() -> Option<f32> {
    DISPLAY.with_borrow(|d| {
        if !((d.busy && d.requested.is_some()) || d.anchor_busy) { return None; }
        // Animation/highlight refreshes keep the current complete image; never
        // flash a "Sharpening view" bar at 10% on every tick.
        if d.refresh && !d.anchor_busy { return None; }
        let elapsed = (perf::now() - d.progress_at).max(0.);
        if elapsed < 250. { return None; }
        let base = d.progress.unwrap_or(0.1);
        if d.worker && d.busy {
            // Worker frames only report start and result: creep toward 92% while
            // waiting so a slow cold compile does not look stuck at 10%.
            let advance = 1.0 - (-elapsed / 6000.0).exp();
            return Some((base + (0.92 - base) * advance as f32).min(0.92));
        }
        Some(base)
    })
}
/// True while a frame or probe is in flight on the shared background worker.
pub(in crate::body) fn shared_pending() -> bool {
    CLIENT_STATE.get() != 3 && pending()
}

pub(super) fn poll(tx: &mut Tx) -> bool {
    let now = perf::now();
    if CLIENT_STATE.get() == 1 && now - CLIENT_AT.get() > 30_000. {
        scene_worker_fallback("startup timeout");
    } else if CLIENT_STATE.get() == 2 {
        // Pipeline compilation on a worker device can take a while on cold/slow
        // drivers; only treat a job that never settles as failed.
        let frame_stuck = FRAME_META.with(|m| m.borrow().as_ref().is_some_and(|meta| now - meta.started > 120_000.));
        let probe_stuck = PROBE_META.with(|m| m.borrow().as_ref().is_some_and(|meta| now - meta.started > 120_000.));
        if frame_stuck || probe_stuck { scene_worker_fallback("job timeout"); }
    }
    DISPLAY.with_borrow_mut(|d| {
        if (d.busy && d.requested.is_some()) || d.anchor_busy {
            tx.wake_after(std::time::Duration::from_millis(wake_ms()));
        }
        std::mem::take(&mut d.dirty)
    })
}
pub(in crate::body) fn pending() -> bool {
    DISPLAY.with_borrow(|d| (d.busy && d.requested.is_some()) || d.anchor_busy)
}
/// World-space hit positions of the material runs rendered in the current
/// view, projected through the live scene camera. Fixed labels therefore stay
/// put while their leaders follow the surface as it rotates or zooms.
pub(in crate::body) fn visible(
    z: &super::Ladder,
    w: f32,
    h: f32,
    offset: f32,
) -> Vec<Anchor> {
    DISPLAY.with_borrow(|d| {
        let chain = z.chain().key;
        let scene = z.current().scene;
        if d.points_chain == Some(chain) && d.points_scene == Some(scene) && !d.points.is_empty() {
            let mut out = Vec::with_capacity(d.points.len());
            for p in &d.points {
                if let Some(point) = project(z, p.point, w, h, offset) {
                    out.push(Anchor {
                        id: p.id,
                        point,
                        area: p.area,
                        run: p.run,
                    });
                }
            }
            return out;
        }
        // An authored or earlier complete frame seeds layout before world points arrive.
        if d.requested == d.shown
            && let Some(s) = d.requested
            && s.chain == chain
            && s.scene == scene
        {
            return d.anchors.clone();
        }
        Vec::new()
    })
}

fn normalize(v: [f32; 3]) -> Option<[f32; 3]> {
    let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    (len > 1e-8).then(|| [v[0] / len, v[1] / len, v[2] / len])
}
fn dot3(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn project(z: &super::Ladder, point: [f32; 3], w: f32, h: f32, offset: f32) -> Option<[f32; 2]> {
    if z.dive.is_some() || !point.iter().all(|v| v.is_finite()) {
        return None;
    }
    let (a, _, blend) = super::cameras(z);
    if blend < 0.999 {
        return None;
    }
    let eye = [a[1], a[2], a[3]];
    let look = [a[4], a[5], a[6]];
    let sub = |u: [f32; 3], v: [f32; 3]| [u[0] - v[0], u[1] - v[1], u[2] - v[2]];
    let fw = normalize(sub(look, eye))?;
    let rt = normalize(cross3(fw, [0., 1., 0.]))?;
    let up = cross3(rt, fw);
    let d = sub(point, eye);
    let depth = dot3(d, fw);
    if depth <= 1e-5 {
        return None;
    }
    let focal = 1. / 17_f32.to_radians().tan();
    let ux = focal * dot3(d, rt) / depth;
    let uy = focal * dot3(d, up) / depth;
    let aspect = w / h.max(1.);
    let (sx, sy, shift) = if w > 0. && w < 760. && h > 0. {
        // Match zoom.rs's mobile frame uniform: U(31)=side/h and U(32)=shift.
        let [side, shift] = super::super::atlas::mobile_stage(w, h);
        (side / w.max(1.), side / h.max(1.), shift)
    } else {
        let scale = aspect.clamp(0.2, 1.);
        (scale / aspect, scale, 0.)
    };
    Some([
        0.5 + 0.5 * (ux * sx + offset + 2. * z.pan[0]),
        0.5 - 0.5 * (uy * sy + shift - 2. * z.pan[1]),
    ])
}

/// Decide once per camera. A pressure change during playback must never
/// replace an already sharp Rune surface with a temporary preview.
pub(in crate::body) fn surface(
    shader: &ElementShader,
    w: f32,
    h: f32,
    dpr: f32,
    pressure: u8,
    labels: bool,
    chain: &'static str,
    scene: u8,
) -> Option<El> {
    let mut scale = dpr.min((8_294_400. / (w * h).max(1.)).sqrt());
    // Background worker path: the worker owns a GPU device and renders the
    // scene frame into a transferable buffer. Real GPUs render at full stage
    // resolution; only a genuine software adapter uses the compact draft.
    let use_worker = scene_worker_mode();
    let software_fallback = !use_worker && software_adapter();
    if use_worker {
        if software_adapter() {
            let mut s = (6_000. / (w * h).max(1.)).sqrt();
            if w * s > FRAME_MAX as f32 { s = FRAME_MAX as f32 / w; }
            if h * s > FRAME_MAX as f32 { s = FRAME_MAX as f32 / h; }
            scale = scale.min(s);
        } else {
            // Cap transfer size (~1.8M pixels) while preserving full sharpness.
            scale = scale.min((1_800_000. / (w * h).max(1.)).sqrt()).max(0.05);
        }
    } else if software_adapter() {
        // Component fallback for a genuine software adapter.
        let mut s = (6_000. / (w * h).max(1.)).sqrt();
        if w * s > FRAME_MAX as f32 { s = FRAME_MAX as f32 / w; }
        if h * s > FRAME_MAX as f32 { s = FRAME_MAX as f32 / h; }
        scale = scale.min(s);
    }
    let mut params = shader.uniform_data().resolve().0;
    params[9][2] = 0.;
    if use_worker {
        params[1][1] = if software_adapter() { -2.0 } else {
            match WORK_LEVEL.get() { 0 => 0.75, 1 => 0.30, _ => 0.10 }
        };
    } else if software_adapter() { params[1][1] = -2.0; }
    params[15] = [
        (w * scale).ceil().max(1.),
        (h * scale).ceil().max(1.),
        0.,
        0.,
    ];
    let shot = Shot {
        shader: shader.spec().content_hash(),
        params,
        chain,
        scene,
    };
    // A compact low-resolution ID grid supplies label anchors and world
    // surface points without waiting for a full-resolution tiled frame.
    let mut anchor_start: Option<(Device, Queue)> = None;
    let mut frame_start: Option<(Device, Queue, Shot, u64)> = None;
    let mut worker_frame: Option<(Shot, u64, String)> = None;
    let mut worker_probe: Option<(Params, u32, u32)> = None;
    let probe_gw = if software_adapter() { 64 } else { ANCHOR_W };
    let probe_gh = ((probe_gw as f32) * h.max(1.) / w.max(1.)).round().clamp(1., ANCHOR_MAX_H as f32) as u32;
    let result: Option<El> = DISPLAY.with_borrow_mut(|d| {
        let moved = d.points_chain != Some(chain) || d.points_scene != Some(scene);
        if moved {
            d.points.clear();
            d.anchors.clear();
            d.points_chain = Some(chain);
            d.points_scene = Some(scene);
            d.anchor_tried = None;
            ANCHOR_EPOCH.set(ANCHOR_EPOCH.get().wrapping_add(1));
        }
        let want_tile = slow_adapter() || pressure == 5;
        if d.requested.is_none_or(|old| !old.same_camera(shot)) {
            d.direct = None;
            d.tiled = want_tile;
        } else if !want_tile && d.shown.is_some_and(|old| old.same_camera(shot)) {
            d.tiled = false;
        }
        if d.requested
            .is_some_and(|old| !old.same_camera(shot) || old.params[1][2] != shot.params[1][2])
        {
            GENERATION.set(GENERATION.get().wrapping_add(1));
        }
        d.requested = Some(shot);
        if labels && d.anchor_tried != Some((chain, scene)) && d.failed != Some(shot.shader) && !ANCHOR_ACTIVE.get() {
            if use_worker {
                // Serialize the probe after the colour frame: one WebGPU map at a time
                // avoids stalls on SwiftShader and keeps the probe from delaying the image.
                if !d.busy && gpu::idle() && d.shown.is_some_and(|old| old.same_camera(shot)) {
                    d.anchor_busy = true;
                    d.progress = Some(0.08);
                    d.progress_at = perf::now();
                    d.refresh = false;
                    d.worker = false;
                    worker_probe = Some((params, probe_gw, probe_gh));
                }
            } else if !(software_fallback && (d.busy || !d.shown.is_some_and(|old| old.same_camera(shot)))) {
                // On the software draft pipeline, serialize the probe after the draft
                // frame: two map_async submissions in flight on one raw device stalled
                // under SwiftShader. The frame-completion dirty wake retries this branch.
                match gpu::scene_device() {
                    Some((dev, q)) => {
                        d.anchor_busy = true;
                        d.progress = Some(0.08);
                        d.progress_at = perf::now();
                        d.refresh = false;
                        d.worker = false;
                        anchor_start = Some((dev, q));
                    }
                    // A lazy window device may still be warming; its invalidate wake retries us.
                    None => {}
                }
            }
        }
        if use_worker {
            d.direct = None;
            let same_camera = d.shown.is_some_and(|old| old.same_camera(shot));
            if !d.busy && !d.anchor_busy && gpu::idle()
                && (!same_camera || d.shown != Some(shot)) && d.failed != Some(shot.shader)
            {
                d.busy = true;
                d.progress = Some(0.10);
                d.progress_at = perf::now();
                d.refresh = same_camera;
                d.worker = true;
                worker_frame = Some((shot, GENERATION.get(), shader.spec().source().to_owned()));
            }
            if d.shown.is_some() {
                return Some(el().absolute(0., 0.).size(w, h).pixels(&d.image));
            }
            return Some(el().size(w, h));
        }
        if software_adapter() {
            // Software fallback: render one static draft frame on the fragment
            // probe pipeline (compute strips and live element previews are far
            // too slow on SwiftShader) and keep the last complete image while
            // a new camera/level frame is prepared.
            d.direct = None;
            if d.shown.is_some_and(|old| old.same_camera(shot)) {
                return Some(el().absolute(0., 0.).size(w, h).pixels(&d.image));
            }
            if !d.busy && !d.anchor_busy && d.failed != Some(shot.shader) {
                if let Some((dev, q)) = gpu::scene_device() {
                    d.busy = true;
                    d.progress = Some(0.18);
                    d.progress_at = perf::now();
                    d.refresh = false;
                    d.worker = false;
                    frame_start = Some((dev, q, shot, GENERATION.get()));
                }
            }
            if d.shown.is_some() {
                return Some(el().absolute(0., 0.).size(w, h).pixels(&d.image));
            }
            return None;
        }
        if !d.tiled || d.failed == Some(shot.shader) {
            d.direct = Some(shader.clone());
            return None;
        }
        if !d.busy && d.shown != Some(shot) {
            let (dev, q) = match gpu::scene_device() {
                Some(v) => v,
                None => {
                    // Raw device is warming asynchronously; keep the last image or a clean
                    // stage and let the device-ready invalidation trigger the strips.
                    return Some(match d.shown {
                        Some(_) => el().absolute(0., 0.).size(w, h).pixels(&d.image),
                        None => el().size(w, h),
                    });
                }
            };
            d.busy = true;
            d.progress = Some(0.04);
            d.progress_at = perf::now();
            d.refresh = d.shown.is_some_and(|old| old.same_camera(shot));
            d.worker = false;
            let renderer = d
                .renderer
                .take()
                .filter(|r| r.shader == shot.shader && r.dev == dev);
            let spec = shader.spec().clone();
            let generation = GENERATION.get();
            spawn_local(async move {
                let renderer = match renderer {
                    Some(r) => r,
                    None => match Renderer::new(dev, q, spec).await {
                        Some(r) => r,
                        None => return failed(shot.shader),
                    },
                };
                renderer.next(shot, generation, Vec::new(), perf::now());
            });
        }
        if d.shown.is_some_and(|old| old.same_camera(shot)) {
            d.direct = None;
            return Some(el().absolute(0., 0.).size(w, h).pixels(&d.image));
        }
        if let Some(old) = &d.direct {
            return Some(crate::eye::raster_layer(
                old.clone(),
                w,
                h,
                8_294_400. / dpr.powi(2),
            ));
        }
        if slow_adapter() {
            // A live fragment preview competes with the tiled strips on a busy
            // software queue and can starve both. Keep the last complete image
            // (even from the previous camera) or a clean stage while the small
            // strips finish; the labelled progress bar shows the state.
            if d.shown.is_some() {
                return Some(el().absolute(0., 0.).size(w, h).pixels(&d.image));
            }
            return Some(el().size(w, h));
        }
        // Hold one inexpensive frame at the destination until the first
        // complete image arrives. Do not resubmit it on every clock tick.
        let mut preview = params;
        preview[0][1] = 0.;
        preview[1][1] = -2.;
        let uniforms = preview
            .iter()
            .flatten()
            .take(38)
            .fold(rune::ShaderUniforms::new(), |u, &x| u.f32(x));
        perf::mark("scene-samples", 1.);
        perf::mark("scene-budget-kpx", 54.);
        Some(crate::eye::raster_layer(
            shader.clone().uniforms(uniforms),
            w,
            h,
            54_000. / dpr.powi(2),
        ))
    });
    if let Some((dev, q)) = anchor_start {
        start_anchor(dev, q, shader.spec().clone(), params, chain, scene);
    }
    if let Some((shot, generation, source)) = worker_frame {
        start_worker_frame(shot, generation, source);
    }
    if let Some((base, gw, gh)) = worker_probe {
        start_worker_probe(chain, scene, base, gw, gh, shader.spec().source().to_owned());
    }
    if let Some((dev, q, shot, generation)) = frame_start {
        spawn_slow_frame(dev, q, shader.spec().clone(), shot, generation);
    }
    result
}

/// Render one static draft frame on the fragment pipeline for a software adapter.
fn spawn_slow_frame(dev: Device, q: Queue, spec: ShaderSpec, shot: Shot, generation: u64) {
    let start = perf::now();
    spawn_local(async move {
        let shader = spec.content_hash();
        let Some(gpu) = prepare_anchor_gpu(dev, q, spec, shader).await else {
            failed(shader);
            return;
        };
        if generation != GENERATION.get() {
            DISPLAY.with_borrow_mut(|d| {
                d.busy = false;
                d.dirty = true;
                d.progress = if d.anchor_busy { d.progress } else { None };
            });
            return;
        }
        let [fw, fh, _, _] = shot.params[15];
        let rw = (fw.round() as u32).clamp(1, FRAME_MAX);
        let rh = (fh.round() as u32).clamp(1, FRAME_MAX);
        let mut grid = shot.params;
        grid[1][1] = -2.;
        grid[15] = [rw as f32, rh as f32, rw as f32, rh as f32];
        let data: Vec<u8> = grid.into_iter().flatten().flat_map(f32::to_le_bytes).collect();
        gpu.q.write_buffer(&gpu.frame_uniform, 0, &data);
        let bytes = u64::from(FRAME_ROW_BYTES) * u64::from(rh);
        let mut enc = gpu.dev.create_command_encoder(&Default::default());
        {
            let targets = [Some(RenderPassColorAttachment {
                view: &gpu.frame_view,
                depth_slice: None,
                resolve_target: None,
                ops: Operations { load: LoadOp::Clear(Color::BLACK), store: StoreOp::Store },
            })];
            let mut pass = enc.begin_render_pass(&RenderPassDescriptor {
                label: Some("Atlas slow frame"),
                color_attachments: &targets,
                ..Default::default()
            });
            pass.set_viewport(0.0, 0.0, rw as f32, rh as f32, 0.0, 1.0);
            pass.set_pipeline(&gpu.frame_pipe);
            pass.set_bind_group(0, &gpu.frame_bind, &[]);
            pass.draw(0..3, 0..1);
        }
        enc.copy_texture_to_buffer(
            gpu._frame_tex.as_image_copy(),
            TexelCopyBufferInfo {
                buffer: &gpu.frame_read,
                layout: TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(FRAME_ROW_BYTES),
                    rows_per_image: Some(rh),
                },
            },
            Extent3d { width: rw, height: rh, depth_or_array_layers: 1 },
        );
        gpu.q.submit([enc.finish()]);
        DISPLAY.with_borrow_mut(|d| {
            if d.busy {
                d.progress = Some(0.72);
                d.progress_at = perf::now();
            }
        });
        let read = gpu.frame_read.clone();
        read.clone().map_async(MapMode::Read, ..bytes, move |result| {
            if result.is_err() { failed(shader); return; }
            let mut rgba = vec![0u8; (rw * rh * 4) as usize];
            {
                let Ok(data) = read.get_mapped_range(..bytes) else { failed(shader); return; };
                let row_bytes = (rw * 4) as usize;
                for y in 0..rh as usize {
                    let src = y * FRAME_ROW_BYTES as usize;
                    rgba[y * row_bytes..(y + 1) * row_bytes]
                        .copy_from_slice(&data[src..src + row_bytes]);
                }
            }
            read.unmap();
            DISPLAY.with_borrow_mut(|d| {
                d.busy = false;
                d.image.replace(rw, rh, rgba);
                d.shown = Some(shot);
                d.dirty = true;
                d.progress = if d.anchor_busy { d.progress } else { None };
                perf::mark("scene-resolved", perf::now() - start);
                perf::mark("scene-resolved-kpx", f64::from(rw * rh) / 1e3);
            });
        });
    });
}

fn failed(shader: u64) {
    DISPLAY.with_borrow_mut(|d| {
        d.failed = Some(shader);
        d.busy = false;
        d.dirty = true;
    });
    perf::mark("scene-tile-failed", 1.);
}

struct Renderer {
    shader: u64,
    spec: ShaderSpec,
    dev: Device,
    q: Queue,
    pipe: ComputePipeline,
    bind: BindGroup,
    uniform: Buffer,
    output: Buffer,
    read: Buffer,
    pixels: f32,
}
impl Drop for Renderer {
    fn drop(&mut self) {
        self.uniform.destroy();
        self.output.destroy();
        self.read.destroy();
    }
}
impl Renderer {
    async fn new(dev: Device, q: Queue, spec: ShaderSpec) -> Option<Self> {
        let code = format!("{}\n{}", include_str!("tiles.wgsl"), spec.source());
        // The asynchronous precompile promise and error-scope pop can stall an
        // already busy software device; create the pipeline directly so the first
        // strip always starts. Shaders are validated at build time by oculum-wgslcheck.
        let module = dev.create_shader_module(ShaderModuleDescriptor {
            label: Some("Atlas rows"),
            source: ShaderSource::Wgsl(code.into()),
        });
        let pipe = dev.create_compute_pipeline(&ComputePipelineDescriptor {
            label: Some("Atlas rows"),
            layout: None,
            module: &module,
            entry_point: Some("render_rows"),
            compilation_options: Default::default(),
            cache: None,
        });
        let buffer = |size, usage| {
            dev.create_buffer(&BufferDescriptor {
                label: None,
                size,
                usage,
                mapped_at_creation: false,
            })
        };
        let uniform = buffer(256, BufferUsages::UNIFORM | BufferUsages::COPY_DST);
        let bytes = u64::from(CAPACITY) * 4;
        let output = buffer(bytes, BufferUsages::STORAGE | BufferUsages::COPY_SRC);
        let read = buffer(bytes, BufferUsages::COPY_DST | BufferUsages::MAP_READ);
        let bind = dev.create_bind_group(&BindGroupDescriptor {
            label: None,
            layout: &pipe.get_bind_group_layout(0),
            entries: &[
                BindGroupEntry {
                    binding: 0,
                    resource: uniform.as_entire_binding(),
                },
                BindGroupEntry {
                    binding: 1,
                    resource: output.as_entire_binding(),
                },
            ],
        });
        Some(Self {
            shader: spec.content_hash(),
            spec,
            dev,
            q,
            pipe,
            bind,
            uniform,
            output,
            read,
            pixels: if software_adapter() { 4096. } else { 8192. },
        })
    }
    fn next(mut self, shot: Shot, generation: u64, mut rgba: Vec<u8>, start: f64) {
        let mut params = shot.params;
        // If a strip revealed that this adapter is actually slow, finish the
        // remaining strips at one sample rather than stalling for minutes.
        // Genuine software uses the draft path; slow hardware keeps full
        // resolution and full ray steps, dropping only supersampling to 1.
        if software_adapter() { params[1][1] = params[1][1].min(-2.0); }
        else if SLOW.get() { params[1][1] = params[1][1].min(0.25); }
        let [w, h, _, _] = params[15].map(|v| v as u32);
        let y = rgba.len() as u32 / (4 * w);
        if generation != GENERATION.get() || y == h {
            DISPLAY.with_borrow_mut(|d| {
                d.busy = false;
                d.dirty = true;
                d.progress = if d.anchor_busy { d.progress } else { None };
                d.renderer = Some(self);
                if generation == GENERATION.get() {
                    for pixel in rgba.chunks_exact_mut(4) {
                        pixel[3] = 255;
                    }
                    d.image.replace(w, h, rgba);
                    d.shown = Some(shot);
                    perf::mark("scene-resolved", perf::now() - start);
                    perf::mark("scene-resolved-kpx", f64::from(w * h) / 1e3);
                } else {
                    perf::mark("scene-interrupted", 1.);
                }
            });
            return;
        }
        if y == 0 {
            rgba.reserve((w * h * 4) as usize);
        }
        if super::super::quality::yield_to_input() {
            spawn_local(async move {
                crate::web::sleep(16).await;
                self.next(shot, generation, rgba, start);
            });
            return;
        }
        let rows = (self.pixels as u32 / w).max(1).min(h - y);
        params[15][2] = y as f32;
        params[15][3] = rows as f32;
        let bytes = u64::from(rows * w) * 4;
        let t = perf::now();
        let data: Vec<_> = params
            .into_iter()
            .flatten()
            .flat_map(f32::to_le_bytes)
            .collect();
        self.q.write_buffer(&self.uniform, 0, &data);
        let mut enc = self.dev.create_command_encoder(&Default::default());
        {
            let mut pass = enc.begin_compute_pass(&Default::default());
            pass.set_pipeline(&self.pipe);
            pass.set_bind_group(0, &self.bind, &[]);
            pass.dispatch_workgroups(w.div_ceil(8), rows.div_ceil(8), 1);
        }
        enc.copy_buffer_to_buffer(&self.output, 0, &self.read, 0, bytes);
        self.q.submit([enc.finish()]);
        self.read
            .clone()
            .map_async(MapMode::Read, ..bytes, move |result| {
                if result.is_err() {
                    return failed(shot.shader);
                }
                {
                    let Ok(data) = self.read.get_mapped_range(..bytes) else {
                        return failed(shot.shader);
                    };
                    rgba.extend_from_slice(&data);
                }
                self.read.unmap();
                let ms = (perf::now() - t).max(1.);
                perf::mark("scene-strip", ms);
                if ms > 600.0 && !software_adapter() {
                    SLOW.set(true);
                    // Larger strips keep slow hardware overhead low without
                    // touching resolution; animation is paused by quality pace.
                    self.pixels = self.pixels.max(32_768.);
                }
                let fraction = (y + rows) as f32 / h.max(1) as f32;
                DISPLAY.with_borrow_mut(|d| { if d.busy && generation == GENERATION.get() { d.progress = Some(0.04 + 0.86 * fraction.clamp(0.0, 1.0)); } });
                let floor = if software_adapter() { 4096. } else if SLOW.get() { 32_768. } else { 1024. };
                self.pixels =
                    (self.pixels * (12. / ms as f32).clamp(0.35, 2.)).clamp(floor, CAPACITY as f32);
                self.next(shot, generation, rgba, start);
            });
    }
}

const ANCHOR_W: u32 = 128;
const ANCHOR_MAX_H: u32 = 160;
const ANCHOR_ROW_BYTES: u32 = ANCHOR_W * 8; // RGBA16F

const FRAME_MAX: u32 = 256;
const FRAME_ROW_BYTES: u32 = FRAME_MAX * 4; // RGBA8, 1024 bytes per row

#[derive(Clone)]
struct AnchorGpu {
    shader: u64,
    dev: Device,
    q: Queue,
    pipe: RenderPipeline,
    bind: BindGroup,
    frame_pipe: RenderPipeline,
    frame_bind: BindGroup,
    uniform: Buffer,
    frame_uniform: Buffer,
    _tex: Texture,
    view: TextureView,
    read: Buffer,
    _frame_tex: Texture,
    frame_view: TextureView,
    frame_read: Buffer,
}

fn half_to_f32(bits: u16) -> f32 {
    let sign = ((bits >> 15) as u32) << 31;
    let exp = ((bits >> 10) & 0x1f) as u32;
    let frac = (bits & 0x3ff) as u32;
    if exp == 0 {
        if frac == 0 {
            f32::from_bits(sign)
        } else {
            let mut f = frac;
            let mut e = -14i32;
            while f & 0x400 == 0 {
                f <<= 1;
                e -= 1;
            }
            f &= 0x3ff;
            f32::from_bits(sign | (((e + 127) as u32) << 23) | (f << 13))
        }
    } else if exp == 0x1f {
        f32::from_bits(sign | 0x7f80_0000 | (frac << 13))
    } else {
        f32::from_bits(sign | ((exp + 112) << 23) | (frac << 13))
    }
}

async fn prepare_anchor_gpu(dev: Device, q: Queue, spec: ShaderSpec, shader: u64) -> Option<AnchorGpu> {
    if let Some(gpu) = ANCHOR_GPU.with_borrow(|p| {
        p.as_ref().filter(|g| g.shader == shader && g.dev == dev).cloned()
    }) {
        return Some(gpu);
    }
    perf::mark("scene-anchor-pre", 1.);
    dev.on_uncaptured_error(std::sync::Arc::new(|err| {
        web_sys::console::warn_1(&format!("GPU probe error: {err:?}").into());
    }));
    let code = format!("{}\n{}", include_str!("probe.wgsl"), spec.source());
    let module = dev.create_shader_module(ShaderModuleDescriptor {
        label: Some("Atlas anchor probe"),
        source: ShaderSource::Wgsl(code.into()),
    });
    let pipe = dev.create_render_pipeline(&RenderPipelineDescriptor {
        label: Some("Atlas anchor probe"),
        layout: None,
        cache: None,
        multiview_mask: None,
        vertex: VertexState {
            module: &module,
            entry_point: Some("probe_vs"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        primitive: Default::default(),
        multisample: Default::default(),
        depth_stencil: None,
        fragment: Some(FragmentState {
            module: &module,
            entry_point: Some("probe_fs"),
            compilation_options: Default::default(),
            targets: &[Some(ColorTargetState {
                format: TextureFormat::Rgba16Float,
                blend: None,
                write_mask: ColorWrites::ALL,
            })],
        }),
    });
    perf::mark("scene-anchor-probe-pipe", 1.);
    let frame_pipe = dev.create_render_pipeline(&RenderPipelineDescriptor {
        label: Some("Atlas slow frame"),
        layout: None,
        cache: None,
        multiview_mask: None,
        vertex: VertexState {
            module: &module,
            entry_point: Some("probe_vs"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        primitive: Default::default(),
        multisample: Default::default(),
        depth_stencil: None,
        fragment: Some(FragmentState {
            module: &module,
            entry_point: Some("frame_fs"),
            compilation_options: Default::default(),
            targets: &[Some(ColorTargetState {
                format: TextureFormat::Rgba8Unorm,
                blend: None,
                write_mask: ColorWrites::ALL,
            })],
        }),
    });
    let buffer = |size, usage| {
        dev.create_buffer(&BufferDescriptor {
            label: None,
            size,
            usage,
            mapped_at_creation: false,
        })
    };
    let uniform = buffer(256, BufferUsages::UNIFORM | BufferUsages::COPY_DST);
    let frame_uniform = buffer(256, BufferUsages::UNIFORM | BufferUsages::COPY_DST);
    let tex = dev.create_texture(&TextureDescriptor {
        label: Some("Atlas anchor probe target"),
        size: Extent3d { width: ANCHOR_W, height: ANCHOR_MAX_H, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: TextureDimension::D2,
        format: TextureFormat::Rgba16Float,
        usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = tex.create_view(&TextureViewDescriptor::default());
    let read = buffer(u64::from(ANCHOR_ROW_BYTES) * u64::from(ANCHOR_MAX_H), BufferUsages::COPY_DST | BufferUsages::MAP_READ);
    let bind = dev.create_bind_group(&BindGroupDescriptor {
        label: Some("Atlas anchor probe bind"),
        layout: &pipe.get_bind_group_layout(0),
        entries: &[BindGroupEntry { binding: 0, resource: uniform.as_entire_binding() }],
    });
    let frame_bind = dev.create_bind_group(&BindGroupDescriptor {
        label: Some("Atlas slow frame bind"),
        layout: &frame_pipe.get_bind_group_layout(0),
        entries: &[BindGroupEntry { binding: 0, resource: frame_uniform.as_entire_binding() }],
    });
    let frame_tex = dev.create_texture(&TextureDescriptor {
        label: Some("Atlas slow frame target"),
        size: Extent3d { width: FRAME_MAX, height: FRAME_MAX, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: TextureDimension::D2,
        format: TextureFormat::Rgba8Unorm,
        usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let frame_view = frame_tex.create_view(&TextureViewDescriptor::default());
    let frame_read = buffer(u64::from(FRAME_ROW_BYTES) * u64::from(FRAME_MAX), BufferUsages::COPY_DST | BufferUsages::MAP_READ);
    let gpu = AnchorGpu {
        shader, dev, q, pipe, bind, frame_pipe, frame_bind, uniform, frame_uniform,
        _tex: tex, view, read, _frame_tex: frame_tex, frame_view, frame_read,
    };
    ANCHOR_GPU.with_borrow_mut(|p| *p = Some(gpu.clone()));
    Some(gpu)
}

fn finish_anchor_failed(chain: &'static str, scene: u8) {
    ANCHOR_ACTIVE.set(false);
    DISPLAY.with_borrow_mut(|d| {
        if d.points_chain == Some(chain) && d.points_scene == Some(scene) {
            d.anchor_tried = Some((chain, scene));
            d.anchor_busy = false;
            d.progress = if d.busy { d.progress } else { None };
        }
        d.dirty = true;
    });
    perf::mark("scene-anchor-failed", 1.);
}

fn start_anchor(dev: Device, q: Queue, spec: ShaderSpec, params: Params, chain: &'static str, scene: u8) {
    perf::mark("scene-anchor-start", 1.);
    let epoch = ANCHOR_EPOCH.get().wrapping_add(1);
    ANCHOR_EPOCH.set(epoch);
    ANCHOR_ACTIVE.set(true);
    let start = perf::now();
    spawn_local(async move {
        let shader = spec.content_hash();
        let Some(gpu) = prepare_anchor_gpu(dev, q, spec, shader).await else {
            finish_anchor_failed(chain, scene);
            return;
        };
        if epoch != ANCHOR_EPOCH.get() {
            ANCHOR_ACTIVE.set(false);
            DISPLAY.with_borrow_mut(|d| {
                d.anchor_busy = false;
                d.progress = if d.busy { d.progress } else { None };
                d.dirty = true;
            });
            return;
        }
        let [fw, fh, _, _] = params[15];
        let gw = if software_adapter() { 64 } else { ANCHOR_W };
        let gh = ((gw as f32) * fh.max(1.) / fw.max(1.)).round().clamp(1., ANCHOR_MAX_H as f32) as u32;
        let mut grid = params;
        grid[1][1] = -2.; // draft + economical: IDs/positions only
        grid[15] = [gw as f32, gh as f32, gw as f32, gh as f32];
        let data: Vec<u8> = grid.into_iter().flatten().flat_map(f32::to_le_bytes).collect();
        gpu.q.write_buffer(&gpu.uniform, 0, &data);
        let bytes = u64::from(ANCHOR_ROW_BYTES) * u64::from(gh);
        let mut enc = gpu.dev.create_command_encoder(&Default::default());
        {
            let targets = [Some(RenderPassColorAttachment {
                view: &gpu.view,
                depth_slice: None,
                resolve_target: None,
                ops: Operations { load: LoadOp::Clear(Color::TRANSPARENT), store: StoreOp::Store },
            })];
            let mut pass = enc.begin_render_pass(&RenderPassDescriptor {
                label: Some("Atlas anchor probe"),
                color_attachments: &targets,
                ..Default::default()
            });
            pass.set_viewport(0.0, 0.0, gw as f32, gh as f32, 0.0, 1.0);
            pass.set_pipeline(&gpu.pipe);
            pass.set_bind_group(0, &gpu.bind, &[]);
            pass.draw(0..3, 0..1);
        }
        enc.copy_texture_to_buffer(
            gpu._tex.as_image_copy(),
            TexelCopyBufferInfo {
                buffer: &gpu.read,
                layout: TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(ANCHOR_ROW_BYTES),
                    rows_per_image: Some(gh),
                },
            },
            Extent3d { width: gw, height: gh, depth_or_array_layers: 1 },
        );
        gpu.q.submit([enc.finish()]);
        perf::mark("scene-anchor-grid-submit", 1.);
        DISPLAY.with_borrow_mut(|d| {
            if d.anchor_busy {
                d.progress = Some(0.45);
                d.progress_at = perf::now();
            }
        });
        let read = gpu.read.clone();
        read.clone().map_async(MapMode::Read, ..bytes, move |result| {
            perf::mark("scene-anchor-grid-read", 1.);
            if result.is_err() { finish_anchor_failed(chain, scene); return; }
            let mut buckets: Vec<Vec<(u32, u32, [f32; 3])>> = vec![Vec::new(); 256];
            {
                let Ok(data) = read.get_mapped_range(..bytes) else { finish_anchor_failed(chain, scene); return; };
                for gy in 0..gh {
                    let row = (gy * ANCHOR_ROW_BYTES) as usize;
                    for gx in 0..gw {
                        let off = row + gx as usize * 8;
                        let f = |k: usize| half_to_f32(u16::from_le_bytes([data[off + k * 2], data[off + k * 2 + 1]]));
                        let id = f(3).round();
                        if !(id >= 1.0 && id <= 255.0) { continue; }
                        let p = [f(0), f(1), f(2)];
                        if p.iter().all(|v| v.is_finite()) && p.iter().any(|v| *v != 0.0) {
                            buckets[id as usize].push((gx, gy, p));
                        }
                    }
                }
            }
            read.unmap();
            ANCHOR_ACTIVE.set(false);
            if epoch != ANCHOR_EPOCH.get() {
                DISPLAY.with_borrow_mut(|d| {
                    d.anchor_busy = false;
                    d.progress = if d.busy { d.progress } else { None };
                    d.dirty = true;
                });
                return;
            }
            let mut anchors = Vec::new();
            let mut points = Vec::new();
            for (id, pixels) in buckets.into_iter().enumerate() {
                if pixels.is_empty() { continue; }
                let n = pixels.len() as f32;
                let mx = pixels.iter().map(|p| p.0 as f32).sum::<f32>() / n;
                let my = pixels.iter().map(|p| p.1 as f32).sum::<f32>() / n;
                let &(gx, gy, p) = pixels.iter().min_by(|a, b| {
                    let da = (a.0 as f32 - mx).powi(2) + (a.1 as f32 - my).powi(2);
                    let db = (b.0 as f32 - mx).powi(2) + (b.1 as f32 - my).powi(2);
                    da.total_cmp(&db)
                }).unwrap();
                let area = pixels.len() as u32;
                anchors.push(Anchor {
                    id,
                    point: [(gx as f32 + 0.5) / gw as f32, (gy as f32 + 0.5) / gh as f32],
                    area,
                    run: area,
                });
                points.push(ProbePoint { id, point: p, area, run: area });
            }
            let ok = !anchors.is_empty();
            DISPLAY.with_borrow_mut(|d| {
                if d.points_chain == Some(chain) && d.points_scene == Some(scene) {
                    if ok {
                        d.anchors = anchors;
                        d.points = points;
                        perf::mark("scene-probe", 1.);
                    }
                    d.anchor_tried = Some((chain, scene));
                    d.anchor_busy = false;
                    d.progress = if d.busy { d.progress } else { None };
                    d.dirty = true;
                }
            });
            if ok {
                perf::mark("scene-anchor", perf::now() - start);
            } else {
                perf::mark("scene-anchor-failed", 1.);
            }
        });
    });
}

// ============================================================================
// Background scene worker: frame rendering and prerender off the UI thread.
// ============================================================================
const WORKER_MAX_PIXELS: u32 = 3_000_000;

#[derive(Clone)]
struct WorkerProbePipe {
    pipe: RenderPipeline,
    bind: BindGroup,
    uniform: Buffer,
}
#[derive(Clone)]
struct WorkerPipe {
    dev: Device,
    q: Queue,
    module: Rc<ShaderModule>,
    frame_pipe: RenderPipeline,
    frame_bind: BindGroup,
    frame_uniform: Buffer,
    /// Built lazily on the first probe so turning labels on never delays the
    /// first guide image on a cold/slow shader compile.
    probe: Rc<RefCell<Option<WorkerProbePipe>>>,
}
#[derive(Clone)]
struct WorkerTarget {
    w: u32,
    h: u32,
    row: u32,
    _tex: Texture,
    view: TextureView,
    read: Buffer,
}
#[derive(Clone)]
struct WorkerProbeTarget {
    _tex: Texture,
    view: TextureView,
    read: Buffer,
}
thread_local! {
    static WORKER_PIPE: RefCell<HashMap<String, WorkerPipe>> = RefCell::new(HashMap::new());
    static WORKER_TARGET: RefCell<Option<WorkerTarget>> = const { RefCell::new(None) };
    static WORKER_PROBE: RefCell<Option<WorkerProbeTarget>> = const { RefCell::new(None) };
    /// Every job up to this id is cancelled. Ids only grow.
    static WORKER_CANCEL: Cell<u32> = const { Cell::new(0) };
    static WORKER_QUEUE: RefCell<VecDeque<SceneRequest>> = const { RefCell::new(VecDeque::new()) };
    static WORKER_ACTIVE: Cell<bool> = const { Cell::new(false) };
}
struct SceneRequest { op: u32, id: u32, source: String, params: Vec<f32>, w: u32, h: u32 }
/// True while a guide frame/probe owns the shared worker device.
pub(in crate::body) fn worker_scene_busy() -> bool { WORKER_ACTIVE.get() }
/// Called by the body worker after a body job finishes so a queued scene job can start.
pub(in crate::body) fn worker_body_done() {
    if WORKER_ACTIVE.get() { return; }
    let _ = pump_scene_queue();
}
fn pump_scene_queue() -> bool {
    if WORKER_ACTIVE.get() || super::super::gpu::worker_body_busy() { return false; }
    while let Some(req) = WORKER_QUEUE.with_borrow_mut(|q| q.pop_front()) {
        if req.id <= WORKER_CANCEL.get() { continue; }
        WORKER_ACTIVE.set(true);
        spawn_local(async move { run_scene_job(req).await; });
        return true;
    }
    false
}
fn scene_release() {
    WORKER_ACTIVE.set(false);
    if !pump_scene_queue() {
        super::super::gpu::worker_resume_body();
    }
}

async fn worker_pipe(source: String) -> Option<WorkerPipe> {
    if let Some(p) = WORKER_PIPE.with_borrow(|pipes| pipes.get(&source).cloned()) {
        return Some(p);
    }
    let (dev, q) = match super::super::gpu::worker_scene_device().await {
        Some(pair) => pair,
        None => {
            let mut desc = InstanceDescriptor::new_without_display_handle();
            desc.backends = Backends::BROWSER_WEBGPU;
            let adapter = Instance::new(desc).request_adapter(&Default::default()).await.ok()?;
            adapter.request_device(&DeviceDescriptor::default()).await.ok()?
        }
    };
    let code = format!("{}\n{}", include_str!("probe.wgsl"), source);
    let module = Rc::new(dev.create_shader_module(ShaderModuleDescriptor {
        label: Some("Scene worker module"),
        source: ShaderSource::Wgsl(code.into()),
    }));
    let make_pipe = |entry: &'static str, format: TextureFormat| dev.create_render_pipeline(&RenderPipelineDescriptor {
        label: Some("Scene worker pipeline"),
        layout: None,
        cache: None,
        multiview_mask: None,
        vertex: VertexState {
            module: &module,
            entry_point: Some("probe_vs"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        primitive: Default::default(),
        multisample: Default::default(),
        depth_stencil: None,
        fragment: Some(FragmentState {
            module: &module,
            entry_point: Some(entry),
            compilation_options: Default::default(),
            targets: &[Some(ColorTargetState { format, blend: None, write_mask: ColorWrites::ALL })],
        }),
    });
    let frame_pipe = make_pipe("frame_fs", TextureFormat::Rgba8Unorm);
    let make_uniform = || dev.create_buffer(&BufferDescriptor {
        label: Some("Scene worker uniform"),
        size: 256,
        usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let frame_uniform = make_uniform();
    let make_bind = |pipe: &RenderPipeline, uniform: &Buffer| dev.create_bind_group(&BindGroupDescriptor {
        label: Some("Scene worker bind"),
        layout: &pipe.get_bind_group_layout(0),
        entries: &[BindGroupEntry { binding: 0, resource: uniform.as_entire_binding() }],
    });
    let frame_bind = make_bind(&frame_pipe, &frame_uniform);
    let state = WorkerPipe {
        dev, q, module, frame_pipe, frame_bind, frame_uniform,
        probe: Rc::new(RefCell::new(None)),
    };
    WORKER_PIPE.with_borrow_mut(|pipes| { pipes.insert(source, state.clone()); });
    Some(state)
}

fn worker_post_error(kind: u32, id: u32) {
    let port = js_sys::global().unchecked_into::<DedicatedWorkerGlobalScope>();
    let msg = Array::new();
    msg.push(&JsValue::from(kind));
    msg.push(&JsValue::from(id));
    msg.push(&JsValue::from("frame failed"));
    let _ = port.post_message(&msg);
}

/// Worker entry point: op 1 renders a colour frame; op 2 renders the compact
/// annotation probe and returns anchors/world points.
/// Called from render.js with (op, id, source, params64, width, height).
#[wasm_bindgen]
pub fn scene_job(op: u32, id: u32, source: String, params: Vec<f32>, w: u32, h: u32) {
    if (op != 1 && op != 2) || w == 0 || h == 0 || w > 4096 || h > 4096
        || w.saturating_mul(h) > WORKER_MAX_PIXELS || (op == 2 && (w > ANCHOR_W || h > ANCHOR_MAX_H))
    {
        worker_post_error(if op == 2 { 2 } else { 1 }, id);
        return;
    }
    WORKER_QUEUE.with_borrow_mut(|q| q.push_back(SceneRequest { op, id, source, params, w, h }));
    pump_scene_queue();
}
async fn run_scene_job(req: SceneRequest) {
    let SceneRequest { op, id, source, params, w, h } = req;
        let started = perf::now();
        let Some(pipe) = worker_pipe(source).await else {
            worker_post_error(if op == 2 { 2 } else { 1 }, id);
            scene_release();
            return;
        };
        if id <= WORKER_CANCEL.get() { scene_release(); return; }
        let mut p = [0f32; 64];
        for (i, v) in params.iter().take(64).enumerate() { p[i] = *v; }
        p[60] = w as f32; p[61] = h as f32; p[62] = w as f32; p[63] = h as f32;
        let bytes: Vec<u8> = p.iter().flat_map(|v| v.to_le_bytes()).collect();
        if op == 1 {
            let row = (w * 4).div_ceil(256) * 256;
            let target = WORKER_TARGET.with_borrow_mut(|slot| {
                let reuse = slot.as_ref().is_some_and(|t| t.w == w && t.h == h);
                if !reuse {
                    let tex = pipe.dev.create_texture(&TextureDescriptor {
                        label: Some("Scene worker target"),
                        size: Extent3d { width: w, height: h, depth_or_array_layers: 1 },
                        mip_level_count: 1,
                        sample_count: 1,
                        dimension: TextureDimension::D2,
                        format: TextureFormat::Rgba8Unorm,
                        usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::COPY_SRC,
                        view_formats: &[],
                    });
                    let view = tex.create_view(&TextureViewDescriptor::default());
                    let read = pipe.dev.create_buffer(&BufferDescriptor {
                        label: Some("Scene worker readback"),
                        size: u64::from(row) * u64::from(h),
                        usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
                        mapped_at_creation: false,
                    });
                    *slot = Some(WorkerTarget { w, h, row, _tex: tex, view, read });
                }
                slot.clone().unwrap()
            });
            pipe.q.write_buffer(&pipe.frame_uniform, 0, &bytes);
            let read_bytes = u64::from(row) * u64::from(h);
            let mut enc = pipe.dev.create_command_encoder(&Default::default());
            {
                let targets = [Some(RenderPassColorAttachment {
                    view: &target.view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: Operations { load: LoadOp::Clear(Color::BLACK), store: StoreOp::Store },
                })];
                let mut pass = enc.begin_render_pass(&RenderPassDescriptor {
                    label: Some("Scene worker frame"),
                    color_attachments: &targets,
                    ..Default::default()
                });
                pass.set_viewport(0.0, 0.0, w as f32, h as f32, 0.0, 1.0);
                pass.set_pipeline(&pipe.frame_pipe);
                pass.set_bind_group(0, &pipe.frame_bind, &[]);
                pass.draw(0..3, 0..1);
            }
            enc.copy_texture_to_buffer(
                target._tex.as_image_copy(),
                TexelCopyBufferInfo {
                    buffer: &target.read,
                    layout: TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: Some(h) },
                },
                Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            );
            pipe.q.submit([enc.finish()]);
            let read = target.read.clone();
            read.clone().map_async(MapMode::Read, ..read_bytes, move |res| {
                if res.is_err() { worker_post_error(1, id); scene_release(); return; }
                let mut rgba = vec![0u8; (w * h * 4) as usize];
                {
                    let Ok(data) = read.get_mapped_range(..read_bytes) else {
                        read.unmap(); worker_post_error(1, id); scene_release(); return;
                    };
                    let row_bytes = (w * 4) as usize;
                    for y in 0..h as usize {
                        let src = y * row as usize;
                        rgba[y * row_bytes..(y + 1) * row_bytes]
                            .copy_from_slice(&data[src..src + row_bytes]);
                    }
                }
                read.unmap();
                let ms = (perf::now() - started) as f32;
                let port = js_sys::global().unchecked_into::<DedicatedWorkerGlobalScope>();
                let msg = Array::new();
                msg.push(&JsValue::from(1u32));
                msg.push(&JsValue::from(id));
                msg.push(&JsValue::from(w));
                msg.push(&JsValue::from(h));
                msg.push(&JsValue::from(ms));
                let pixels = Uint8Array::from(rgba.as_slice()).buffer();
                let transfers = Array::new();
                transfers.push(&pixels);
                msg.push(&pixels);
                let _ = port.post_message_with_transfer(&msg, &transfers);
                scene_release();
            });
        } else {
            let probe = {
                let mut slot = pipe.probe.borrow_mut();
                if slot.is_none() {
                    let probe_pipe = pipe.dev.create_render_pipeline(&RenderPipelineDescriptor {
                        label: Some("Scene worker probe pipeline"),
                        layout: None,
                        cache: None,
                        multiview_mask: None,
                        vertex: VertexState {
                            module: &pipe.module,
                            entry_point: Some("probe_vs"),
                            compilation_options: Default::default(),
                            buffers: &[],
                        },
                        primitive: Default::default(),
                        multisample: Default::default(),
                        depth_stencil: None,
                        fragment: Some(FragmentState {
                            module: &pipe.module,
                            entry_point: Some("probe_fs"),
                            compilation_options: Default::default(),
                            targets: &[Some(ColorTargetState { format: TextureFormat::Rgba16Float, blend: None, write_mask: ColorWrites::ALL })],
                        }),
                    });
                    let uniform = pipe.dev.create_buffer(&BufferDescriptor {
                        label: Some("Scene worker probe uniform"),
                        size: 256,
                        usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
                        mapped_at_creation: false,
                    });
                    let bind = pipe.dev.create_bind_group(&BindGroupDescriptor {
                        label: Some("Scene worker probe bind"),
                        layout: &probe_pipe.get_bind_group_layout(0),
                        entries: &[BindGroupEntry { binding: 0, resource: uniform.as_entire_binding() }],
                    });
                    *slot = Some(WorkerProbePipe { pipe: probe_pipe, bind, uniform });
                }
                slot.clone().unwrap()
            };
            let target = WORKER_PROBE.with_borrow_mut(|slot| {
                if slot.is_none() {
                    let tex = pipe.dev.create_texture(&TextureDescriptor {
                        label: Some("Scene worker probe"),
                        size: Extent3d { width: ANCHOR_W, height: ANCHOR_MAX_H, depth_or_array_layers: 1 },
                        mip_level_count: 1,
                        sample_count: 1,
                        dimension: TextureDimension::D2,
                        format: TextureFormat::Rgba16Float,
                        usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::COPY_SRC,
                        view_formats: &[],
                    });
                    let view = tex.create_view(&TextureViewDescriptor::default());
                    let read = pipe.dev.create_buffer(&BufferDescriptor {
                        label: Some("Scene worker probe readback"),
                        size: u64::from(ANCHOR_ROW_BYTES) * u64::from(ANCHOR_MAX_H),
                        usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
                        mapped_at_creation: false,
                    });
                    *slot = Some(WorkerProbeTarget { _tex: tex, view, read });
                }
                slot.clone().unwrap()
            });
            pipe.q.write_buffer(&probe.uniform, 0, &bytes);
            let read_bytes = u64::from(ANCHOR_ROW_BYTES) * u64::from(h);
            let mut enc = pipe.dev.create_command_encoder(&Default::default());
            {
                let targets = [Some(RenderPassColorAttachment {
                    view: &target.view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: Operations { load: LoadOp::Clear(Color::TRANSPARENT), store: StoreOp::Store },
                })];
                let mut pass = enc.begin_render_pass(&RenderPassDescriptor {
                    label: Some("Scene worker probe"),
                    color_attachments: &targets,
                    ..Default::default()
                });
                pass.set_viewport(0.0, 0.0, w as f32, h as f32, 0.0, 1.0);
                pass.set_pipeline(&probe.pipe);
                pass.set_bind_group(0, &probe.bind, &[]);
                pass.draw(0..3, 0..1);
            }
            enc.copy_texture_to_buffer(
                target._tex.as_image_copy(),
                TexelCopyBufferInfo {
                    buffer: &target.read,
                    layout: TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(ANCHOR_ROW_BYTES), rows_per_image: Some(h) },
                },
                Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            );
            pipe.q.submit([enc.finish()]);
            let read = target.read.clone();
            read.clone().map_async(MapMode::Read, ..read_bytes, move |res| {
                if res.is_err() { worker_post_error(2, id); scene_release(); return; }
                let mut anchor_flat: Vec<f32> = Vec::new();
                let mut point_flat: Vec<f32> = Vec::new();
                {
                    let Ok(data) = read.get_mapped_range(..read_bytes) else {
                        read.unmap(); worker_post_error(2, id); scene_release(); return;
                    };
                    let mut buckets: Vec<Vec<(u32, u32, [f32; 3])>> = vec![Vec::new(); 256];
                    for gy in 0..h {
                        let row = (gy * ANCHOR_ROW_BYTES) as usize;
                        for gx in 0..w {
                            let off = row + gx as usize * 8;
                            let f = |k: usize| half_to_f32(u16::from_le_bytes([data[off + k * 2], data[off + k * 2 + 1]]));
                            let mid = f(3).round();
                            if !(mid >= 1.0 && mid <= 255.0) { continue; }
                            let pt = [f(0), f(1), f(2)];
                            if pt.iter().all(|v| v.is_finite()) && pt.iter().any(|v| *v != 0.0) {
                                buckets[mid as usize].push((gx, gy, pt));
                            }
                        }
                    }
                    for (mid, pixels) in buckets.into_iter().enumerate() {
                        if pixels.is_empty() { continue; }
                        let n = pixels.len() as f32;
                        let mx = pixels.iter().map(|p| p.0 as f32).sum::<f32>() / n;
                        let my = pixels.iter().map(|p| p.1 as f32).sum::<f32>() / n;
                        let &(gx, gy, pt) = pixels.iter().min_by(|a, b| {
                            let da = (a.0 as f32 - mx).powi(2) + (a.1 as f32 - my).powi(2);
                            let db = (b.0 as f32 - mx).powi(2) + (b.1 as f32 - my).powi(2);
                            da.total_cmp(&db)
                        }).unwrap();
                        let area = pixels.len() as f32;
                        anchor_flat.extend_from_slice(&[mid as f32, (gx as f32 + 0.5) / w as f32, (gy as f32 + 0.5) / h as f32, area, area]);
                        point_flat.extend_from_slice(&[mid as f32, pt[0], pt[1], pt[2], area, area]);
                    }
                }
                read.unmap();
                let ms = (perf::now() - started) as f32;
                let port = js_sys::global().unchecked_into::<DedicatedWorkerGlobalScope>();
                let msg = Array::new();
                msg.push(&JsValue::from(2u32));
                msg.push(&JsValue::from(id));
                msg.push(&JsValue::from(ms));
                let af = Float32Array::from(anchor_flat.as_slice()).buffer();
                let pf = Float32Array::from(point_flat.as_slice()).buffer();
                msg.push(&af); msg.push(&pf);
                let transfers = Array::new();
                transfers.push(&af); transfers.push(&pf);
                let _ = port.post_message_with_transfer(&msg, &transfers);
                scene_release();
            });
        }
}

#[wasm_bindgen]
pub fn scene_cancel(id: u32) { WORKER_CANCEL.set(WORKER_CANCEL.get().max(id)); }

/// Worker entry point: precompile the frame pipeline while the user is still on
/// the organ view, so the first ladder/guide image does not wait for cold shader
/// compilation. Probe stays lazy until labels are actually requested.
#[wasm_bindgen]
pub fn scene_warm(source: String) {
    spawn_local(async move {
        let started = perf::now();
        let ok = worker_pipe(source).await.is_some();
        let ms = if ok { (perf::now() - started) as f32 } else { -1. };
        let port = js_sys::global().unchecked_into::<DedicatedWorkerGlobalScope>();
        let msg = Array::new();
        msg.push(&JsValue::from(3u32));
        msg.push(&JsValue::from(0u32));
        msg.push(&JsValue::from(ms));
        let _ = port.post_message(&msg);
    });
}

// ------------------------------- main-thread client -------------------------
#[derive(Clone)]
struct FrameMeta { id: u32, shot: Shot, generation: u64, started: f64 }
struct FrameJob { id: u32, source: String, params: Vec<f32>, iw: u32, ih: u32 }
#[derive(Clone)]
struct ProbeMeta { id: u32, epoch: u64, chain: &'static str, scene: u8, started: f64 }
struct ProbeJob { id: u32, source: String, params: Vec<f32>, gw: u32, gh: u32 }

fn scene_worker_fallback(reason: &str) {
    if CLIENT_STATE.replace(3) == 3 { return; }
    web_sys::console::warn_1(&format!("Scene worker unavailable ({reason}); using the window renderer.").into());
    FRAME_QUEUED.with(|q| *q.borrow_mut() = None);
    FRAME_META.with(|m| *m.borrow_mut() = None);
    PROBE_QUEUED.with(|q| *q.borrow_mut() = None);
    PROBE_META.with(|m| *m.borrow_mut() = None);
    WORK_SLOW.set(false);
    ANCHOR_ACTIVE.set(false);
    DISPLAY.with_borrow_mut(|d| {
        d.busy = false;
        d.anchor_busy = false;
        d.direct = None;
        d.progress = None;
        d.dirty = true;
        // Hardware fallback renders compute strips on the raw device instead of a
        // full-stage live ElementShader, which can block Rune's present on slow GPUs.
        d.tiled = true;
    });
    perf::mark("scene-worker-failed", 1.);
}

/// The shared whole-body worker is ready to accept guide frame/probe jobs too.
pub(in crate::body) fn shared_worker_ready() {
    if CLIENT_STATE.get() != 1 { return; }
    CLIENT_STATE.set(2);
    perf::mark("scene-worker-ready", 1.);
    let job = FRAME_QUEUED.with(|q| q.borrow_mut().take());
    if let Some(job) = job { send_frame_job(&job); }
    let probe = PROBE_QUEUED.with(|q| q.borrow_mut().take());
    if let Some(job) = probe { send_probe_job(&job); }
}
/// The shared worker failed before a waiting guide scene could be dispatched.
pub(in crate::body) fn shared_worker_unavailable() {
    if CLIENT_STATE.get() == 1 {
        scene_worker_fallback("body worker unavailable");
    }
}

fn connect_scene_worker() {
    CLIENT_STATE.set(1);
    CLIENT_AT.set(perf::now());
    if gpu::shared_worker_ready() {
        shared_worker_ready();
    } else if gpu::shared_worker_failed() {
        scene_worker_fallback("body worker unavailable");
    }
    // Otherwise the shared body worker is still starting; body_worker_message()
    // calls shared_worker_ready() or shared_worker_unavailable() when it settles.
}

fn scene_worker_mode() -> bool {
    // Guide scene frame/probe jobs share the whole-body worker's wgpu device (one
    // background device total). Only when that worker is unavailable does the
    // window raw-device renderer take over (software draft or tiled compute strips).
    match CLIENT_STATE.get() {
        3 => false,
        2 => true,
        1 => true,
        _ => { connect_scene_worker(); CLIENT_STATE.get() != 3 }
    }
}

pub(in crate::body) fn scene_worker_message(data: JsValue) {
    if let Some(s) = data.as_string() {
        if s == "ready" {
            shared_worker_ready();
        } else if s == "incompatible" {
            scene_worker_fallback("incompatible module");
        }
        return;
    }
    if !Array::is_array(&data) { return; }
    let a = Array::from(&data);
    match a.get(0).as_f64().unwrap_or(0.) as u32 {
        1 => handle_frame_result(&a),
        2 => handle_probe_result(&a),
        3 => perf::mark("scene-worker-warm", a.get(2).as_f64().unwrap_or(-1.)),
        _ => {}
    }
}

fn send_frame_job(job: &FrameJob) {
    perf::mark("scene-worker-job", 1.);
    let msg = Array::new();
    msg.push(&JsValue::from("scene"));
    msg.push(&JsValue::from(1u32));
    msg.push(&JsValue::from(job.id));
    msg.push(&JsValue::from(job.source.as_str()));
    let params = Float32Array::from(job.params.as_slice());
    msg.push(&params);
    msg.push(&JsValue::from(job.iw));
    msg.push(&JsValue::from(job.ih));
    let ok = gpu::shared_post(&msg);
    if !ok { scene_worker_fallback("post message failed"); }
}

fn start_worker_frame(shot: Shot, generation: u64, source: String) {
    let id = NEXT_JOB.get().max(1);
    NEXT_JOB.set(id.wrapping_add(1).max(1));
    let iw = shot.params[15][0].round().clamp(1., 4096.) as u32;
    let ih = shot.params[15][1].round().clamp(1., 4096.) as u32;
    let mut params = Vec::with_capacity(64);
    for v in shot.params.iter().flatten() { params.push(*v); }
    while params.len() < 64 { params.push(0.); }
    let job = FrameJob { id, source, params, iw, ih };
    FRAME_META.with(|m| *m.borrow_mut() = Some(FrameMeta { id, shot, generation, started: perf::now() }));
    if CLIENT_STATE.get() == 2 {
        send_frame_job(&job);
    } else {
        FRAME_QUEUED.with(|q| *q.borrow_mut() = Some(job));
    }
}

fn handle_frame_result(a: &Array) {
    let id = a.get(1).as_f64().unwrap_or(0.) as u32;
    // Compare first: a late result of a cancelled job must leave the current one alone.
    let Some(meta) = FRAME_META.with(|m| m.borrow_mut().take_if(|m| m.id == id)) else { return; };
    if a.get(2).as_string().is_some() {
        scene_worker_fallback("frame error");
        return;
    }
    let iw = a.get(2).as_f64().unwrap_or(0.) as u32;
    let ih = a.get(3).as_f64().unwrap_or(0.) as u32;
    let worker_ms = a.get(4).as_f64().unwrap_or(0.);
    let pixels = Uint8Array::new(&a.get(5));
    if iw == 0 || ih == 0 || pixels.length() != iw.saturating_mul(ih).saturating_mul(4) {
        scene_worker_fallback("pixel size mismatch");
        return;
    }
    let rgba = pixels.to_vec();
    let total = (perf::now() - meta.started).max(1.);
    if meta.generation != GENERATION.get() {
        DISPLAY.with_borrow_mut(|d| {
            d.busy = false;
            d.dirty = true;
            d.progress = if d.anchor_busy { d.progress } else { None };
        });
        perf::mark("scene-interrupted", 1.);
        return;
    }
    DISPLAY.with_borrow_mut(|d| {
        d.image.replace(iw, ih, rgba);
        d.shown = Some(meta.shot);
        d.busy = false;
        d.dirty = true;
        d.progress = if d.anchor_busy { d.progress } else { None };
    });
    perf::mark("scene-resolved", total);
    perf::mark("scene-resolved-kpx", f64::from(iw * ih) / 1e3);
    perf::mark("scene-frame-worker", worker_ms);
    if !software_adapter() {
        let now = perf::now();
        let level = WORK_LEVEL.get();
        if total > 110. && level < 2 {
            WORK_LEVEL.set(level + 1);
            WORK_FAST.set(0);
        } else if total < 55. && level > 0 {
            let f = WORK_FAST.get().saturating_add(1);
            if f >= 10 { WORK_LEVEL.set(level - 1); WORK_FAST.set(0); } else { WORK_FAST.set(f); }
        } else {
            WORK_FAST.set(0);
        }
        if total > 200. {
            WORK_SLOW.set(true);
            if WORK_PROBE_AT.get() <= now { WORK_PROBE_AT.set(now + 4000.); }
        } else if total < 90. {
            WORK_SLOW.set(false);
        }
    }
}

fn send_probe_job(job: &ProbeJob) {
    perf::mark("scene-worker-probe", 1.);
    let msg = Array::new();
    msg.push(&JsValue::from("scene"));
    msg.push(&JsValue::from(2u32));
    msg.push(&JsValue::from(job.id));
    msg.push(&JsValue::from(job.source.as_str()));
    let params = Float32Array::from(job.params.as_slice());
    msg.push(&params);
    msg.push(&JsValue::from(job.gw));
    msg.push(&JsValue::from(job.gh));
    let ok = gpu::shared_post(&msg);
    if !ok { scene_worker_fallback("probe post failed"); }
}

fn start_worker_probe(chain: &'static str, scene: u8, base: Params, gw: u32, gh: u32, source: String) {
    ANCHOR_ACTIVE.set(true);
    let id = NEXT_JOB.get().max(1);
    NEXT_JOB.set(id.wrapping_add(1).max(1));
    let mut grid = base;
    grid[1][1] = -2.;
    grid[15] = [gw as f32, gh as f32, gw as f32, gh as f32];
    let mut params = Vec::with_capacity(64);
    for v in grid.iter().flatten() { params.push(*v); }
    while params.len() < 64 { params.push(0.); }
    let job = ProbeJob { id, source, params, gw, gh };
    PROBE_META.with(|m| *m.borrow_mut() = Some(ProbeMeta {
        id, epoch: ANCHOR_EPOCH.get(), chain, scene, started: perf::now(),
    }));
    if CLIENT_STATE.get() == 2 {
        send_probe_job(&job);
    } else {
        PROBE_QUEUED.with(|q| *q.borrow_mut() = Some(job));
    }
}

fn handle_probe_result(a: &Array) {
    let id = a.get(1).as_f64().unwrap_or(0.) as u32;
    let matches = PROBE_META.with(|m| m.borrow().as_ref().is_some_and(|m| m.id == id));
    if !matches { return; }
    let Some(meta) = PROBE_META.with(|m| m.borrow_mut().take()) else { return; };
    ANCHOR_ACTIVE.set(false);
    if a.get(2).as_string().is_some() {
        finish_anchor_failed(meta.chain, meta.scene);
        return;
    }
    if meta.epoch != ANCHOR_EPOCH.get() {
        DISPLAY.with_borrow_mut(|d| {
            d.anchor_busy = false;
            d.progress = if d.busy { d.progress } else { None };
            d.dirty = true;
        });
        return;
    }
    let af = Float32Array::new(&a.get(3)).to_vec();
    let pf = Float32Array::new(&a.get(4)).to_vec();
    if af.len() % 5 != 0 || pf.len() % 6 != 0 {
        finish_anchor_failed(meta.chain, meta.scene);
        return;
    }
    let mut anchors = Vec::with_capacity(af.len() / 5);
    for c in af.chunks_exact(5) {
        anchors.push(Anchor {
            id: c[0].round().max(0.) as usize,
            point: [c[1], c[2]],
            area: c[3].round().max(0.) as u32,
            run: c[4].round().max(0.) as u32,
        });
    }
    let mut points = Vec::with_capacity(pf.len() / 6);
    for c in pf.chunks_exact(6) {
        points.push(ProbePoint {
            id: c[0].round().max(0.) as usize,
            point: [c[1], c[2], c[3]],
            area: c[4].round().max(0.) as u32,
            run: c[5].round().max(0.) as u32,
        });
    }
    let ok = !anchors.is_empty();
    DISPLAY.with_borrow_mut(|d| {
        if d.points_chain == Some(meta.chain) && d.points_scene == Some(meta.scene) {
            if ok {
                d.anchors = anchors;
                d.points = points;
                perf::mark("scene-probe", 1.);
            }
            d.anchor_tried = Some((meta.chain, meta.scene));
            d.anchor_busy = false;
            d.progress = if d.busy { d.progress } else { None };
            d.dirty = true;
        }
    });
    if ok {
        perf::mark("scene-anchor", perf::now() - meta.started);
        perf::mark("scene-anchor-grid-read", 1.);
    } else {
        perf::mark("scene-anchor-failed", 1.);
    }
    perf::mark("scene-anchor-worker", a.get(2).as_f64().unwrap_or(0.));
}
