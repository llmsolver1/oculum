//! Mesh rendering is offscreen. Rune owns presentation, overlays and input; colour and
//! structure IDs are delivered together so a pointer always picks the displayed frame.
//! Frames are shaded supersampled and resolved on the GPU (policy in `body::quality`).
use crate::body::{LAYERS, catalog, quality};
use oculum_mesh::{self as mesh, HOME, Layout, RESPIRATORY_CONTEXT, SURVEYS, SYSTEMS};
use std::{
    cell::{Cell, RefCell},
    io::Read,
};
use wasm_bindgen_futures::{JsFuture, spawn_local};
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
}
pub(super) fn software() -> bool { SOFTWARE.get() }
pub(super) fn scene_device() -> Option<(Device,Queue)> {
    if LOST.get() {return None;}
    GPU.with_borrow(|gpu|gpu.as_ref().map(|g|(g.dev.clone(),g.queue.clone())))
}
/// Downloads at once: enough to keep the link busy, few enough that the first packs finish
/// early instead of all of them finishing late.
const MAX_INFLIGHT: u32 = 3;
/// A mesh pack is downloading.
pub(super) fn loading() -> bool {
    downloading() || !ARRIVED.with_borrow(Vec::is_empty)
}
pub(super) fn downloading() -> bool {INFLIGHT.get()!=0}
pub(super) fn changed() -> bool {
    WAKE.replace(false) || LOST.get()
}

pub(super) fn retry() {
    FAILED.set(FAILED.get() & !VIEW.get());
    invalidate();
}

fn invalidate() {
    RESIDENT.set(RESIDENT.get().wrapping_add(1));
    WAKE.set(true);
}

pub(super) fn failed_detail() -> Option<&'static str> {
    let slot = (VIEW.get() & FAILED.get() & !SURVEYS).trailing_zeros() as usize;
    if slot==RESPIRATORY_CONTEXT {return LAYERS.get(7).map(|l|l.1);}
    mesh::model(slot)
        .and_then(|m| LAYERS.get(m.layer))
        .map(|l| l.1)
}
/// Changes whenever packs become drawable (or are lost with the device); part of the stage's
/// frame key, so each arrival refreshes the picture.
pub(super) fn resident_generation() -> u64 {
    RESIDENT.get()
}

/// Per-view progress counts bytes of complete, verified geometry. Exclude the
/// survey, other tabs and optional surface decoration from the denominator.
pub(super) fn progress() -> Option<f32> {
    let active = VIEW.get();
    let ready = resident();
    if active & !ready == 0 || failed_detail().is_some() {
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
/// Device and queue only. Downloads run independently even during GPU readback.
pub fn submit(job: Job) {
    if BUSY.replace(true) {
        return;
    }
    STARTED.set(crate::perf::now());
    spawn_local(async move {
        if let Err(message) = ensure_device().await {
            finish(Err(message));
            return;
        }
        // Keep the same tier through a drag. A moving view without any geometry
        // can still accept its first upload.
        if job.view[14] != 0.0 || !drawable(&job) {
            install_arrived();
        }
        if job.mask != 0 && !drawable(&job) {
            if !loading()
                && let Some(layer) = failed_detail()
            {
                finish(Err(format!("Could not load {layer}.")));
                return;
            }
            BUSY.set(false);
            return;
        }
        DRAWN.set(crate::perf::now());
        GPU.with_borrow_mut(|gpu| gpu.as_mut().unwrap().draw(job));
    });
}
fn finish(frame: Result<Frame, String>) {
    BUSY.set(false);
    let now = crate::perf::now();
    crate::perf::mark("body-frame", now - STARTED.get());
    // Measure rendering and readback only. Slow frames reduce animation cadence.
    let drawn = DRAWN.replace(0.);
    if drawn>0. && matches!(&frame,Ok(f) if f.tag == Tag::Main) {
        quality::mesh_frame(now-drawn);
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
    if job.tag==Tag::Main && job.view[14]==0. && job.view[8]==0.
        && job.view[3]>0.135 && part.primary() && !cfg!(feature="review")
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
        invalidate();
    });
}

/// Recompute the queue from the current view, never from an old navigation.
/// Only one mobile detail upload at a time bounds peak decompression memory.
pub(super) fn request(mask: u64, home: bool, handheld: bool) -> bool {
    if idle() && LOST.replace(false) {
        GPU.set(None);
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

/// Survey membership follows the exact home layers. No view asks for base-only geometry
/// through this tier.
fn system_mask() -> u64 {
    mesh::MODELS
        .iter()
        .filter(|m| m.primary && super::OVERVIEW_MASK & (1 << m.layer) == 0)
        .fold(0, |mask, m| mask | (1 << m.slot))
}

pub(super) fn preview_ready(mask: u64) -> bool {
    let ready = resident();
    if mask & !ready == 0 {
        return true;
    }
    if !loading() {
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
async fn ensure_device() -> Result<(), String> {
    if GPU.with_borrow(Option::is_some) {
        return Ok(());
    }
    let mut desc = InstanceDescriptor::new_without_display_handle();
    desc.backends = Backends::BROWSER_WEBGPU;
    let adapter = Instance::new(desc)
        .request_adapter(&Default::default())
        .await
        .map_err(|e| e.to_string())?;
    let info=adapter.get_info();
    let name=info.name.to_ascii_lowercase();
    // Only real software adapters use the compact static fallback. Never infer
    // software from masked description or an 8192 texture limit: many hardware
    // GPUs report those and must keep the sharp full-resolution path.
    let software = info.device_type==DeviceType::Cpu
        || name.contains("swiftshader") || name.contains("llvmpipe")
        || name.contains("software") || name.contains("subzero");
    SOFTWARE.set(software);
    crate::perf::mark("gpu-software", if software { 1. } else { 0. });
    let (dev, queue) = adapter
        .request_device(&DeviceDescriptor::default())
        .await
        .map_err(|e| e.to_string())?;
    // A lost device (driver reset, memory pressure) is rebuilt on the next frame.
    dev.set_device_lost_callback(|_, _| LOST.set(true));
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
