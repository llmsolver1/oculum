//! A full-screen four-sample pass can monopolise the graphics queue on a
//! software adapter. Split it into cancellable strips and swap only complete
//! images. The camera, tissue phase and pixel footprint stay fixed per job.
use super::super::atlas::annotations::Anchor;
use super::super::gpu;
use crate::perf;
use rune::{El, ElementShader, Pixels, ShaderSpec, Tx, el};
use std::cell::{Cell, RefCell};
use wasm_bindgen_futures::spawn_local;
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
        self.params[1][2] = other.params[1][2];
        self.params[9][2] = other.params[9][2];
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
}
fn slow_adapter() -> bool { gpu::software() || SLOW.get() }
/// True when the active adapter is a software fallback or measured slow.
pub(in crate::body) fn slow_mode() -> bool { slow_adapter() }
/// Last complete tiled image, used to hold the stage during a transition on a
/// software adapter instead of flooding the queue with live fragment previews.
pub(in crate::body) fn still(w: f32, h: f32) -> Option<El> {
    DISPLAY.with_borrow(|d| {
        d.shown.map(|_| el().absolute(0., 0.).size(w, h).pixels(&d.image))
    })
}

pub(in crate::body) fn cancel() {
    DISPLAY.with_borrow_mut(|d| {
        if d.requested.take().is_some() {
            GENERATION.set(GENERATION.get().wrapping_add(1));
            d.direct = None;
        }
    });
}
/// Leaving the ladder invalidates captured anchors and any in-flight grid job.
pub(in crate::body) fn clear() {
    ANCHOR_EPOCH.set(ANCHOR_EPOCH.get().wrapping_add(1));
    DISPLAY.with_borrow_mut(|d| {
        d.anchors.clear();
        d.points.clear();
        d.points_chain = None;
        d.points_scene = None;
        d.anchor_busy = false;
        d.anchor_tried = None;
        d.progress = None;
    });
}
/// Cadence for waking the UI while tiles/anchors are in flight. On a software
/// adapter full UI redraws share the graphics queue with every strip, so poll
/// progress less often; pointer input still redraws immediately.
pub(in crate::body) fn wake_ms() -> u64 { if slow_adapter() { 2500 } else { 24 } }
/// Short render bar fraction while a scene frame or anchor pass is preparing.
pub(in crate::body) fn progress() -> Option<f32> {
    DISPLAY.with_borrow(|d| {
        if d.anchor_busy { d.progress } else if d.busy && d.requested.is_some() { d.progress } else { None }
    })
}

pub(super) fn poll(tx: &mut Tx) -> bool {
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
    // A software adapter cannot afford four rotated samples per pixel at full
    // resolution for an interactive frame. Render a smaller draft image that
    // scales to the stage; labels use the same normalized camera coordinates.
    if slow_adapter() {
        // A software adapter renders a static draft frame at a modest pixel
        // budget with the fragment probe pipeline instead of compute strips.
        let mut s = (6_000. / (w * h).max(1.)).sqrt();
        if w * s > FRAME_MAX as f32 { s = FRAME_MAX as f32 / w; }
        if h * s > FRAME_MAX as f32 { s = FRAME_MAX as f32 / h; }
        scale = scale.min(s);
    }
    let mut params = shader.uniform_data().resolve().0;
    params[9][2] = 0.;
    if slow_adapter() { params[1][1] = -2.0; }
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
    let mut anchor_failed = false;
    let mut frame_start: Option<(Device, Queue, Shot, u64)> = None;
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
            match gpu::scene_device() {
                Some((dev, q)) => {
                    d.anchor_busy = true;
                    d.progress = Some(0.08);
                    anchor_start = Some((dev, q));
                }
                None => anchor_failed = true,
            }
        }
        if slow_adapter() {
            // Software fallback: render one static draft frame on the fragment
            // probe pipeline (compute strips and live element previews are far
            // too slow on SwiftShader) and keep the last complete image while
            // a new camera/level frame is prepared.
            d.direct = None;
            if d.shown.is_some_and(|old| old.same_camera(shot)) {
                return Some(el().absolute(0., 0.).size(w, h).pixels(&d.image));
            }
            if !d.busy && d.failed != Some(shot.shader) {
                if let Some((dev, q)) = gpu::scene_device() {
                    d.busy = true;
                    d.progress = Some(0.18);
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
                None => { d.direct = Some(shader.clone()); return None; }
            };
            d.busy = true;
            d.progress = Some(0.04);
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
    } else if anchor_failed {
        finish_anchor_failed(chain, scene);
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
        DISPLAY.with_borrow_mut(|d| { if d.busy { d.progress = Some(0.72); } });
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
            pixels: if slow_adapter() { 4096. } else { 8192. },
        })
    }
    fn next(mut self, shot: Shot, generation: u64, mut rgba: Vec<u8>, start: f64) {
        let mut params = shot.params;
        // If a strip revealed that this adapter is actually slow, finish the
        // remaining strips at one sample rather than stalling for minutes.
        if slow_adapter() { params[1][1] = params[1][1].min(-2.0); }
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
                if ms > 600.0 && !SLOW.get() { SLOW.set(true); self.pixels = 4096.; }
                let fraction = (y + rows) as f32 / h.max(1) as f32;
                DISPLAY.with_borrow_mut(|d| { if d.busy && generation == GENERATION.get() { d.progress = Some(0.04 + 0.86 * fraction.clamp(0.0, 1.0)); } });
                let floor = if slow_adapter() { 4096. } else { 1024. };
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
        let gw = if slow_adapter() { 64 } else { ANCHOR_W };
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
        DISPLAY.with_borrow_mut(|d| { if d.anchor_busy { d.progress = Some(0.45); } });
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
