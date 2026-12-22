//! Independent single-flight preview and model queues. Cold model compilation
//! must not own the preview's device, readback buffer or completion mailbox.
use crate::{
    eye::{self, EYE_WGSL, PARAMS, PREVIEW_WGSL},
    state::{AppState, CameraPreset, Mode, RenderStyle},
};
use rune::{Cx, El, Pixels, ShaderStatus, Tx, el};
use std::{
    cell::{Cell, RefCell},
    time::Duration,
};
use wasm_bindgen_futures::spawn_local;
use wgpu::*;
pub(crate) mod retina;
mod worker;
pub(crate) mod playback;

/// Initialize transport only once the atlas has an interactive first frame.
/// No eye camera, graphics device or full-detail shader is needed yet.
pub(crate) fn prepare() {
    worker::prepare();
}

const CAPACITY: u32 = 512 * 1024;
const MODEL: usize = 0;
const PREVIEW: usize = 1;
const RETINA: usize = 2;
const LANES: usize = 3;
#[derive(Clone, Copy, PartialEq)]
struct Scene {
    camera: CameraPreset,
    params: [f32; PARAMS],
    w: u32,
    h: u32,
}
impl Scene {
    /// Only playback time, the aura's front and the retinal overlay may advance
    /// while a stationary eye is being drawn in the worker.
    fn same_shot(mut self, other: Self) -> bool {
        for i in [1, 24, 26] {
            self.params[i] = other.params[i];
        }
        self.params[36..].copy_from_slice(&other.params[36..]);
        self == other
    }
}
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Quality {
    Preview,
    Moving,
    Still,
    Cells,
}
impl Quality {
    fn lane(self) -> usize {
        match self {
            Self::Preview => PREVIEW,
            Self::Cells => RETINA,
            _ => MODEL,
        }
    }

    fn class(self, camera: CameraPreset) -> usize {
        if self == Self::Cells {
            3
        } else if self == Self::Preview {
            0
        } else if camera == CameraPreset::Fundus {
            1
        } else {
            2
        }
    }
}
struct Frame {
    scene: Scene,
    quality: Quality,
    w: u32,
    h: u32,
    rgba: Vec<u8>,
    started: f64,
    strip: f32,
}
#[derive(Default)]
struct View {
    image: Pixels,
    spare: Vec<u8>,
    frame: Option<Frame>,
    hover: i32,
    requested: Option<Scene>,
    settle: i64,
    busy: [bool; LANES],
    failed: [bool; LANES],
    moving: bool,
    playing: bool,
    adjusting: bool,
    budgets: [Option<f32>; 4],
    initial: Option<Scene>,
    warmed: bool,
    prepared: [bool; 2],
    cached: [Option<Frame>; 2],
    prefetch: Option<Scene>,
    refining: bool,
    last_change: i64,
    rapid: bool,
}
thread_local! {
    static VIEW:RefCell<View>=RefCell::new(View::default());
    static GPU: [Cell<Option<Renderer>>;LANES] = const { [const { Cell::new(None) }; LANES] };
    static READY: [Cell<Option<Result<Option<Frame>,String>>>;LANES] = const { [const { Cell::new(None) }; LANES] };
}
fn params(s: &AppState, aspect: f32) -> [f32; PARAMS] {
    let mut p = eye::params(s, aspect, 0);
    p[16] = -1.; // Hover is composited from the completed ID plane.
    p[1] = (p[1] * 12.).floor() / 12.;
    if !s.slicer_3d {
        p[32..34].fill(0.);
    }
    p
}

// Prime the actual first frame for the other dimension, including picking IDs.
// Changing tabs resets zoom/pan, so don't bake in the current drag offsets.
fn alternate_scene(s: &AppState, scene: Scene, [w, h]: [f32; 2]) -> Scene {
    let aspect = w / h;
    let camera = if scene.camera == CameraPreset::Section {
        s.last_camera_3d
    } else {
        CameraPreset::Section
    };
    let mut p = scene.params;
    let mut cfg = eye::camera_cfg(camera, 0., 0., s.explode, 1.);
    if camera == CameraPreset::Section {
        cfg = eye::section_cfg_for(s);
        cfg.dist = (20. / aspect.max(0.2)).max(eye::SECTION_HALF_MM);
        cfg.target[0] = 0.;
        p[10] = 0.;
        p[11] = 0.;
        p[31] = 0.;
    } else {
        if aspect < 1. {
            cfg.fov_deg =
                (2. * ((cfg.fov_deg.to_radians() * 0.5).tan() / aspect).atan()).to_degrees();
        }
        p[10] = if camera == CameraPreset::Cutaway {
            0.55
        } else {
            0.
        };
        p[11] = s.explode;
    }
    p[0] = aspect;
    p[2..10].copy_from_slice(&[
        cfg.yaw,
        cfg.pitch,
        cfg.dist,
        cfg.target[0],
        cfg.target[1],
        cfg.target[2],
        1. / (cfg.fov_deg.to_radians() * 0.5).tan(),
        cfg.view_mode,
    ]);
    p[34] = 0.;
    p[35] = if camera == CameraPreset::Orbit {
        1.
    } else {
        0.
    };
    Scene {
        camera,
        params: p,
        w: w.ceil() as u32,
        h: h.ceil() as u32,
    }
}

pub(super) fn loading() -> Option<&'static str> {
    VIEW.with_borrow(|v| {
        if v.failed[MODEL] || v.prepared == [true, true] {
            return None;
        }
        Some(if worker::starting() {
            "Starting eye renderer"
        } else if v.prepared[0] {
            "3D ready · Preparing 2D section"
        } else if v.prepared[1] {
            "2D ready · Preparing 3D detail"
        } else if v.frame.is_some() && v.moving {
            "Preview · Detail resumes at rest"
        } else if v
            .requested
            .is_some_and(|s| s.camera == CameraPreset::Section)
        {
            "Preparing 2D section · 3D next"
        } else {
            "Preparing 3D detail · 2D next"
        })
    })
}

impl Frame {
    fn wanted(&self, v: &View) -> bool {
        if self.quality == Quality::Cells
            || (v.prefetch == Some(self.scene) && self.quality == Quality::Still)
        {
            return true;
        }
        let Some(scene) = v.requested else {
            return false;
        };
        if scene == self.scene {
            return true;
        }
        if v.playing && !v.moving {
            return self.quality == Quality::Still && scene.same_shot(self.scene);
        }
        // Continuous motion can outrun readback. Permit a recent camera/time
        // or active slider sample, never a different camera, mask or style.
        let a = self.scene.params;
        let b = scene.params;
        (v.moving || v.rapid)
            && self.quality != Quality::Still
            && self.started > 0.
            && crate::perf::now() - self.started < 100.
            && self.scene.camera == scene.camera
            && self.scene.w == scene.w
            && self.scene.h == scene.h
            && a[0] == b[0]
            && a[9] == b[9]
            && (v.adjusting || (a[10..15] == b[10..15] && a[33] == b[33]))
            && a[15..24] == b[15..24]
            && a[25] == b[25]
            && a[27..33] == b[27..33]
            && a[34..] == b[34..]
    }
}
/// Primes the Eye device and shader with one small draft frame while the atlas
/// rests. Full-size frames are left for the Eye tab, so touch input on the
/// skeleton is never left waiting behind a background multi-megapixel render.
pub(crate) fn warm(s: &AppState, cx: &mut Cx<AppState>, w: f32, h: f32) {
    if s.camera != CameraPreset::Home || s.micro {
        return;
    }
    VIEW.with_borrow_mut(|v| {
        if v.warmed || v.failed[MODEL] || v.busy[MODEL] || v.prepared[0] {
            return;
        }
        v.warmed = true;
        let m = crate::theme::Metrics::atlas(w, h, true, false);
        let [_, _, width, height, _, _] = eye::view::geometry(s, &m, false);
        let aspect = width / height;
        eye::set_section_fit(aspect, 0.5, 1.);
        let scene = Scene {
            camera: CameraPreset::Home,
            params: params(s, aspect),
            w: width.ceil() as u32,
            h: height.ceil() as u32,
        };
        v.prefetch = Some(scene);
        v.dispatch(scene, Quality::Moving);
        cx.wake_at_unix(cx.unix_ms() + 100);
    });
}

/// Drops the background Eye warm-up when the user starts touching the skeleton,
/// so its remaining work cannot delay the next gesture.
pub(crate) fn release_background() {
    VIEW.with_borrow_mut(|v| {
        if v.prefetch.is_none() && v.initial.is_none() {
            return;
        }
        if v.busy[MODEL] {
            worker::cancel();
        }
        v.prefetch = None;
        v.initial = None;
    });
}

pub fn pick(x: f32, y: f32) -> Option<i32> {
    VIEW.with_borrow(|v| {
        let frame = v.frame.as_ref()?;
        if !frame.wanted(v) || !(0.0..1.0).contains(&x) || !(0.0..1.0).contains(&y) {
            return None;
        }
        let u = ((x * frame.w as f32) as u32).min(frame.w - 1);
        let t = ((y * frame.h as f32) as u32).min(frame.h - 1);
        Some(frame.rgba[((t * frame.w + u) * 4 + 3) as usize] as i32 - 1)
    })
}
impl View {
    fn dispatch(&mut self, scene: Scene, quality: Quality) {
        let lane = quality.lane();
        if self.busy[lane] || self.failed[lane] || playback::busy(lane) {
            return;
        }
        let class = quality.class(scene.camera);
        let budget = match quality {
            Quality::Still if scene.params[18] == 0. => 480_000.,
            Quality::Still => 2_400_000.,
            _ => {
                let measured = self.budgets[class].unwrap_or([96_000., 72_000., 32_000.][class]);
                if self.moving || self.rapid {
                    measured.min([96_000., 72_000., 36_000.][class])
                } else {
                    measured
                }
            }
        };
        let scale = (budget / (scene.w * scene.h) as f32).sqrt().min(1.);
        let w = (scene.w as f32 * scale).ceil() as u32;
        let h = (scene.h as f32 * scale).ceil() as u32;
        let strip = match quality {
            Quality::Still if scene.params[17] > 0. || scene.params[18] > 1. => 8192.,
            Quality::Still => 24576.,
            _ => budget,
        };
        self.busy[lane] = true;
        if lane == MODEL {
            self.refining = quality == Quality::Still;
        }
        worker::submit(Frame {
            scene,
            quality,
            w,
            h,
            rgba: Vec::new(),
            started: 0.,
            strip,
        });
    }

    fn present(&mut self, hover: i32) {
        let Some(f) = &self.frame else { return };
        let mut pixels = std::mem::take(&mut self.spare);
        pixels.clear();
        pixels.reserve(f.rgba.len());
        let id = (hover + 1) as u8;
        for mut pixel in f.rgba.as_chunks::<4>().0.iter().copied() {
            if id != 0 && pixel[3] == id {
                for (value, tint) in pixel.iter_mut().zip([255u16, 201, 87]) {
                    *value = ((u16::from(*value) * 2 + tint) / 3) as u8;
                }
            }
            pixel[3] = 255;
            pixels.extend_from_slice(&pixel);
        }
        self.spare = self.image.replace(f.w, f.h, pixels);
        self.hover = hover;
    }
}
pub fn surface(
    s: &AppState,
    cx: &mut Cx<AppState>,
    w: f32,
    h: f32,
    aspect: f32,
    alternate: [f32; 2],
) -> (El, ShaderStatus) {
    let params = params(s, aspect);
    let hover = s
        .hovered
        .map_or(-1,eye::struct_index);
    let scene = Scene {
        camera: s.camera,
        params,
        w: w.ceil().max(1.) as u32,
        h: h.ceil().max(1.) as u32,
    };
    VIEW.with_borrow_mut(|v| {
        let now = cx.unix_ms();
        let section = usize::from(scene.camera == CameraPreset::Section);
        let moving = s.pointer_drag
            || s.auto_rotate
            || s.slider_active
            || s.interact_until > 0.;
        if moving && !v.moving && v.refining {
            worker::cancel();
        }
        v.moving = moving;
        v.playing = s.scenario_playing && !moving;
        v.adjusting = s.slider_active;
        if v.requested != Some(scene) {
            v.initial = None;
            let tick = v.playing && v.requested.is_some_and(|old| old.same_shot(scene));
            if v.refining && v.prefetch != Some(scene) && !tick {
                worker::cancel();
            }
            v.prefetch = None;
            v.rapid = !tick && now - v.last_change < 90;
            v.last_change = now;
            v.requested = Some(scene);
            v.settle = now + 155;
            if v.cached[section].as_ref().is_some_and(|f| f.scene == scene) {
                let cached = v.cached[section].take().unwrap();
                let previous = v.frame.replace(cached);
                if let Some(old) = previous.filter(|f| f.quality == Quality::Still) {
                    let slot = usize::from(old.scene.camera == CameraPreset::Section);
                    v.cached[slot] = Some(old);
                }
                v.present(hover);
            }
        } else if now >= v.settle {
            v.rapid = false;
        }
        if v.hover != hover {
            v.present(hover);
        }
        {
            let current = v.frame.as_ref().filter(|f| f.scene == scene);
            let intact = s.style == RenderStyle::Realistic
                && !s.slicer_3d
                && !s.isolate_active()
                && (s.cutaway == 0. || s.camera == CameraPreset::Cutaway)
                && s.explode == 0.
                && s.hidden.is_empty()
                && s.system_visible.iter().all(|on| *on)
                && matches!(
                    s.camera,
                    CameraPreset::Home
                        | CameraPreset::Anterior
                        | CameraPreset::Lateral
                        | CameraPreset::Cutaway
                        | CameraPreset::Orbit
                );
            let cold = v.budgets[2].is_none();
            let quality = if v.playing && current.is_none_or(|f| f.quality != Quality::Still) {
                Some(Quality::Still)
            } else if current.is_none() {
                Some(
                    if intact
                        && !v.failed[PREVIEW]
                        && (v.moving
                            || v.rapid
                            || s.draft_kind() == 2
                            || v.frame.is_none()
                            || cold && (v.busy[MODEL] || !s.scenario_playing)
                            || v.failed[MODEL])
                    {
                        Quality::Preview
                    } else {
                        Quality::Moving
                    },
                )
            } else if current.is_some_and(|f| f.quality != Quality::Still) && !v.moving {
                if now >= v.settle {
                    // Give a cold model a small first dispatch before starting
                    // a potentially long supersampled refinement.
                    Some(
                        if current.is_some_and(|f| f.quality == Quality::Preview) && cold {
                            Quality::Moving
                        } else {
                            Quality::Still
                        },
                    )
                } else {
                    cx.wake_at_unix(v.settle);
                    None
                }
            } else {
                None
            };
            if let Some(quality) = quality {
                v.dispatch(scene, quality);
            } else if !v.moving
                && !v.playing
                && !v.busy[MODEL]
                && !v.prepared[1 - section]
                && current.is_some_and(|f| f.quality == Quality::Still)
            {
                let other = alternate_scene(s, scene, alternate);
                v.prefetch = Some(other);
                v.dispatch(other, Quality::Still);
            }
        }
        if v.busy.contains(&true) {
            cx.wake_at_unix(now + 12);
        }
        let layer = el().absolute(0., 0.).size(w, h);
        if v.failed[MODEL] && v.frame.as_ref().is_none_or(|f| f.scene != scene) && !v.busy[PREVIEW]
        {
            (layer, ShaderStatus::Failed)
        } else if v
            .frame
            .as_ref()
            .is_some_and(|f| f.scene.camera == scene.camera)
        {
            (layer.pixels(&v.image), ShaderStatus::Ready)
        } else {
            (layer, ShaderStatus::Pending)
        }
    })
}
pub fn poll(s: &AppState, tx: &mut Tx) -> bool {
    let active = s.mode == Mode::Atlas && !s.body.active && !s.micro && s.mri.is_none();
    let cells = s.mode == Mode::Atlas && !s.body.active && s.micro && s.mri.is_none();
    let sim=s.mode==Mode::Simulation && !s.body.active;
    if active || cells || sim || s.body.active {
        worker::check_startup();
    }
    let film_changed=playback::poll(sim,tx);
    let retina_changed = retina::poll(cells, tx);
    VIEW.with_borrow_mut(|v| {
        if !active && (!s.body.active || v.prefetch.is_none()) {
            if v.requested.is_some() && v.refining {
                worker::cancel();
            }
            v.requested = None;
            v.prefetch = None;
            v.initial = None;
        }
        let mut changed = false;
        for lane in [PREVIEW, MODEL] {
            if !v.busy[lane] {
                continue;
            }
            let Some(result) = READY.with(|r| r[lane].take()) else {
                if active {
                    tx.wake_after(Duration::from_millis(12));
                } else if v.prefetch.is_some() {
                    tx.wake_after(Duration::from_millis(100));
                }
                continue;
            };
            v.busy[lane] = false;
            if lane == MODEL {
                v.refining = false;
            }
            changed = true;
            match result {
                Ok(Some(f)) if v.prefetch == Some(f.scene) && v.requested != Some(f.scene) => {
                    let index = usize::from(f.scene.camera == CameraPreset::Section);
                    if f.quality == Quality::Still {
                        v.cached[index] = Some(f);
                        v.prepared[index] = true;
                    }
                    v.prefetch = None;
                    if let Some(other) = v.initial.take() {
                        v.prefetch = Some(other);
                        v.dispatch(other, Quality::Still);
                        tx.wake_after(Duration::from_millis(100));
                    } else if s.body.active {
                        retina::prepare();
                        tx.wake_after(Duration::from_millis(120));
                    }
                }
                Ok(Some(f)) if active && f.wanted(v) && f.scene.camera == s.camera => {
                    // Input can change before Rune calls surface again.
                    if v.requested.is_some_and(|r| {
                        let latest = Scene { params:params(s,r.params[0]), ..r };
                        r == latest
                            || (v.playing && s.scenario_playing && f.quality == Quality::Still && f.scene.same_shot(latest))
                            || (v.moving && f.quality != Quality::Still)
                    }) && !v.frame.as_ref().is_some_and(|old| {
                        (old.scene == f.scene && old.quality >= f.quality)
                            || (Some(old.scene) == v.requested && f.scene != old.scene)
                            || (old.started > f.started && Some(f.scene) != v.requested)
                    }) {
                        let start = f.started;
                        let label = match f.quality {
                            Quality::Preview => "eye-preview",
                            Quality::Moving => "eye-moving",
                            Quality::Still => "eye-still",
                            Quality::Cells => unreachable!(),
                        };
                        if f.quality == Quality::Still {
                            v.prepared[usize::from(f.scene.camera == CameraPreset::Section)] = true;
                        }
                        if let Some(old) = v
                            .frame
                            .replace(f)
                            .filter(|old| old.quality == Quality::Still)
                        {
                            let slot = usize::from(old.scene.camera == CameraPreset::Section);
                            v.cached[slot] = Some(old);
                        }
                        v.present(v.hover);
                        crate::perf::mark(label, crate::perf::now() - start);
                    }
                }
                Err(message) => {
                    web_sys::console::error_1(&message.into());
                    v.failed[lane] = true;
                }
                _ => {}
            }
        }
        let loading = active && !v.failed[MODEL] && v.prepared != [true, true] && !v.moving;
        if loading {
            tx.wake_after(Duration::from_millis(75));
        }
        film_changed || retina_changed || (active && (changed || loading))
    })
}
struct Renderer {
    dev: Device,
    q: Queue,
    params: Buffer,
    output: Buffer,
    read: Buffer,
    pipeline: ComputePipeline,
    bind: BindGroup,
}
async fn begin(frame: Frame) -> Result<(), String> {
    let lane = frame.quality.lane();
    let gpu = if let Some(gpu) = GPU.with(|g| g[lane].take()) {
        gpu
    } else {
        let cold = crate::perf::now();
        let mut desc = InstanceDescriptor::new_without_display_handle();
        desc.backends = Backends::BROWSER_WEBGPU;
        let a = Instance::new(desc)
            .request_adapter(&Default::default())
            .await
            .map_err(|e| e.to_string())?;
        let (dev, q) = a
            .request_device(&DeviceDescriptor::default())
            .await
            .map_err(|e| e.to_string())?;
        let buffer = |size, usage| {
            dev.create_buffer(&BufferDescriptor {
                label: None,
                size,
                usage,
                mapped_at_creation: false,
            })
        };
        let bytes = u64::from(CAPACITY) * 4;
        let params = buffer(4 * (PARAMS as u64 + 4), BufferUsages::STORAGE | BufferUsages::COPY_DST);
        let output = buffer(bytes, BufferUsages::STORAGE | BufferUsages::COPY_SRC);
        let read = buffer(bytes, BufferUsages::MAP_READ | BufferUsages::COPY_DST);
        let preview = lane == PREVIEW;
        let src = if lane == RETINA {
            crate::cells::CELLS_WGSL
        } else if preview {
            PREVIEW_WGSL
        } else {
            EYE_WGSL
        };
        let code = crate::picking::shader::tiles(src, preview);
        crate::web::precompile(&dev, &code, "render_tile").await;
        let scope = dev.push_error_scope(ErrorFilter::Validation);
        let module = dev.create_shader_module(ShaderModuleDescriptor {
            label: Some("Eye tiles"),
            source: ShaderSource::Wgsl(code.into()),
        });
        let pipe = dev.create_compute_pipeline(&ComputePipelineDescriptor {
            label: None,
            layout: None,
            module: &module,
            entry_point: Some("render_tile"),
            compilation_options: Default::default(),
            cache: None,
        });
        if let Some(err) = scope.pop().await {
            return Err(err.to_string());
        }
        let bind = dev.create_bind_group(&BindGroupDescriptor {
            label: None,
            layout: &pipe.get_bind_group_layout(0),
            entries: &[
                BindGroupEntry {
                    binding: 0,
                    resource: params.as_entire_binding(),
                },
                BindGroupEntry {
                    binding: 1,
                    resource: output.as_entire_binding(),
                },
            ],
        });
        crate::perf::mark(
            if preview {
                "eye-preview-setup"
            } else {
                "eye-model-setup"
            },
            crate::perf::now() - cold,
        );
        Renderer {
            dev,
            q,
            params,
            output,
            read,
            pipeline: pipe,
            bind,
        }
    };
    gpu.next(frame);
    Ok(())
}
impl Renderer {
    fn next(self, mut frame: Frame) {
        let lane = frame.quality.lane();
        let y = frame.rgba.len() as u32 / (4 * frame.w);
        let cancelled = worker::cancelled(&frame);
        if cancelled || y == frame.h {
            GPU.with(|g| g[lane].set(Some(self)));
            worker::finish(lane, Ok((!cancelled).then_some(frame)));
            return;
        }
        let start = crate::perf::now();
        if y == 0 {
            frame.started = start;
        }
        let mut p = frame.scene.params;
        if frame.quality == Quality::Moving {
            p[18] = -2.;
            p[17] = 0.;
        }
        let pixels = if matches!(frame.quality, Quality::Still | Quality::Cells) {
            frame.strip as u32
        } else {
            CAPACITY
        };
        let rows = (pixels / frame.w).max(1).min(frame.h - y);
        let bytes = u64::from(rows * frame.w) * 4;
        let params: Vec<_> = p
            .into_iter()
            .chain([frame.w as f32, frame.h as f32, y as f32, rows as f32])
            .flat_map(f32::to_le_bytes)
            .collect();
        self.q.write_buffer(&self.params, 0, &params);
        let mut enc = self.dev.create_command_encoder(&Default::default());
        {
            let mut pass = enc.begin_compute_pass(&Default::default());
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.bind, &[]);
            pass.dispatch_workgroups(frame.w.div_ceil(8), rows.div_ceil(8), 1);
        }
        enc.copy_buffer_to_buffer(&self.output, 0, &self.read, 0, bytes);
        self.q.submit([enc.finish()]);
        self.read
            .clone()
            .map_async(MapMode::Read, ..bytes, move |result| {
                if result.is_err() {
                    worker::finish(lane, Err("GPU readback failed".into()));
                    return;
                }
                {
                    let Ok(data) = self.read.get_mapped_range(..bytes) else {
                        worker::finish(lane, Err("GPU mapping failed".into()));
                        return;
                    };
                    frame.rgba.extend_from_slice(&data);
                }
                self.read.unmap();
                // Measure submission through map/copy, excluding pipeline setup.
                // Bound changes so a single delayed callback cannot ruin quality.
                let ms = (crate::perf::now() - start).max(1.) as f32;
                if matches!(frame.quality, Quality::Still | Quality::Cells) {
                    frame.strip = (frame.strip * (12. / ms).clamp(0.5, 1.5)).clamp(4096., 131072.);
                } else {
                    let class = frame.quality.class(frame.scene.camera);
                    let count = (frame.w * frame.h) as f32;
                    let target = [16., 24., 28.][class];
                    // A fixed raster size lets Rune reuse its atlas slot.
                    let ratio = target / ms;
                    if (0.9..=1.1).contains(&ratio) {
                        VIEW.with_borrow_mut(|v| {
                            v.budgets[class].get_or_insert(count);
                        });
                    } else {
                        let next = count * ratio.clamp(0.45, 1.25);
                        let budget = next.clamp(
                            [48000., 24000., 12000.][class],
                            [480000., 430000., 105000.][class],
                        );
                        VIEW.with_borrow_mut(|v| v.budgets[class] = Some(budget));
                    }
                }
                self.next(frame);
            });
    }
}
