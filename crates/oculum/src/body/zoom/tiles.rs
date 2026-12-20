//! A full-screen four-sample pass can monopolise the graphics queue on a
//! software adapter. Split it into cancellable strips and swap only complete
//! images. The camera, tissue phase and pixel footprint stay fixed per job.
use super::super::atlas::annotations::{Anchor, anchors};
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
}
impl Shot {
    fn same_camera(mut self, other: Self) -> bool {
        // Time and highlighting can change without moving the camera.
        self.params[0][1] = other.params[0][1];
        self.params[1][2] = other.params[1][2];
        self.params[14][3] = other.params[14][3];
        self == other
    }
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
    // When switching from an already sharp Rune layer, retain its cached
    // uniforms until the first complete frame with material IDs arrives.
    direct: Option<ElementShader>,
}
thread_local! {
    static DISPLAY:RefCell<Display>=RefCell::default();
    static GENERATION:Cell<u64>=const {Cell::new(0)};
}

pub(in crate::body) fn cancel() {
    DISPLAY.with_borrow_mut(|d| {
        if d.requested.take().is_some() {
            GENERATION.set(GENERATION.get().wrapping_add(1));
            d.direct = None;
        }
    });
}

pub(super) fn poll(tx: &mut Tx) -> bool {
    DISPLAY.with_borrow_mut(|d| {
        if d.busy && d.requested.is_some() {
            tx.wake_after(std::time::Duration::from_millis(24));
        }
        std::mem::take(&mut d.dirty)
    })
}
pub(in crate::body) fn pending() -> bool {
    DISPLAY.with_borrow(|d| d.busy && d.requested.is_some())
}
pub(in crate::body) fn visible() -> Vec<Anchor> {
    DISPLAY.with_borrow(|d| match (d.requested, d.shown) {
        (Some(a), Some(b)) if a.same_camera(b) => d.anchors.clone(),
        _ => Vec::new(),
    })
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
) -> Option<El> {
    let scale = dpr.min((8_294_400. / (w * h).max(1.)).sqrt());
    let mut params = shader.uniform_data().resolve().0;
    params[14][3] = if labels { 1. } else { 0. };
    params[15] = [
        (w * scale).ceil().max(1.),
        (h * scale).ceil().max(1.),
        0.,
        0.,
    ];
    let shot = Shot {
        shader: shader.spec().content_hash(),
        params,
    };
    DISPLAY.with_borrow_mut(|d| {
        if d.requested.is_none_or(|old| !old.same_camera(shot)) {
            d.direct = None;
            d.tiled = gpu::software() || pressure == 5 || labels;
        }
        if labels || pressure == 5 {
            d.tiled = true;
        }
        if d.requested
            .is_some_and(|old| !old.same_camera(shot) || old.params[1][2] != shot.params[1][2])
        {
            GENERATION.set(GENERATION.get().wrapping_add(1));
        }
        d.requested = Some(shot);
        if !d.tiled || d.failed == Some(shot.shader) {
            d.direct = Some(shader.clone());
            return None;
        }
        if !d.busy && d.shown != Some(shot) {
            let (dev, q) = gpu::scene_device()?;
            d.busy = true;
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
    })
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
        crate::web::precompile(&dev, &code, "render_rows").await;
        let scope = dev.push_error_scope(ErrorFilter::Validation);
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
        if let Some(err) = scope.pop().await {
            web_sys::console::warn_1(&err.to_string().into());
            return None;
        }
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
            dev,
            q,
            pipe,
            bind,
            uniform,
            output,
            read,
            pixels: 8192.,
        })
    }
    fn next(mut self, shot: Shot, generation: u64, mut rgba: Vec<u8>, start: f64) {
        let mut params = shot.params;
        let [w, h, _, _] = params[15].map(|v| v as u32);
        let y = rgba.len() as u32 / (4 * w);
        if generation != GENERATION.get() || y == h {
            DISPLAY.with_borrow_mut(|d| {
                d.busy = false;
                d.dirty = true;
                d.renderer = Some(self);
                if generation == GENERATION.get() {
                    d.anchors = if shot.params[14][3] > 0.5 {
                        let points = anchors(&rgba, w, h, true);
                        for pixel in rgba.chunks_exact_mut(4) {
                            pixel[3] = 255;
                        }
                        points
                    } else {
                        Vec::new()
                    };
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
                self.pixels =
                    (self.pixels * (12. / ms as f32).clamp(0.35, 2.)).clamp(1024., CAPACITY as f32);
                self.next(shot, generation, rgba, start);
            });
    }
}
