//! Atlas meshes: their packs and the renderer that draws them, both in the render worker; and
//! the page's view of which packs have arrived. Requests and answers go through `link`.
use crate::body::{
    LAYERS, catalog, cpu, link, living, quality,
    reproject::{self, Eye},
    screen::Painted,
    source::Adapter,
    stage,
    tiles::{Load, Pieces},
    wire::*,
    atlas_shader::{EDGE_SAMPLES, variant},
    worker::{self, Clock, Fault, Flight, Readback, Slice, compile, sampled_pass, step_ms, texture, whole_pass},
};
use oculum_stage::level;
use oculum_mesh::{self as mesh, HOME, Layout, MIDDLES, RESPIRATORY_CONTEXT, SURVEYS, SYSTEMS};
use std::{
    cell::{Cell, RefCell},
    ops::Range,
    rc::Rc,
};
use wasm_bindgen_futures::spawn_local;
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
/// Target sets kept alive, so starting and ending a drag seldom makes new ones.
const TARGET_SETS: usize = 2;
/// Points per cell of the depth grid that moves a picture to another camera.
const DEPTH_CELL: u32 = 8;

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
    /// Bind groups for the four passes.
    groups: [BindGroup; 4],
}
impl Drop for Targets {
    fn drop(&mut self) {
        for t in &self.textures {
            t.destroy();
        }
    }
}
struct Studio {
    /// For each pixel of the geometry pass.
    samples: u32,
    /// Widths of tubes by structure, in steps of 0.02 mm, 0 if not known. See `width_of` in model.wgsl.
    widths: Vec<u16>,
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
    ids: RenderPipeline,
    distance: RenderPipeline,
    fibres: Buffer,
    materials: Buffer,
    camera: Buffer,
    finishing: Buffer,
    colors: Option<Buffer>,
    /// Most recently used first. A picture that is being drawn holds its own.
    targets: Vec<Rc<Targets>>,
    layers: [Option<Layer>; 64],
    /// It has drawn before. Drivers finish compiling at the first draw.
    used: bool,
    /// Shaded size of the last picture, and the packs that were there.
    last: ((u32, u32), u64),
}
thread_local! {
    static GPU: RefCell<Option<Studio>> = const { RefCell::new(None) };
    /// Packs downloading now (bit per pack).
    static INFLIGHT: Cell<u64> = const { Cell::new(0) };
    /// Downloaded packs waiting for the device to upload them.
    static ARRIVED: RefCell<Vec<Arrival>> = const { RefCell::new(Vec::new()) };
    static FAILED: Cell<u64> = const { Cell::new(0) };
    static VIEW: Cell<u64> = const { Cell::new(0) };
    /// Bumped whenever the set of drawable packs changes, so the stage redraws.
    static RESIDENT: Cell<u64> = const { Cell::new(0) };
    /// The device was lost: the next step starts over on a new one.
    static LOST: Cell<bool> = const { Cell::new(false) };
    static SOFTWARE: Cell<bool> = const { Cell::new(false) };
    static PIECES: RefCell<Pieces> = RefCell::default();
    static RAW: RefCell<Option<(Device, Queue)>> = const { RefCell::new(None) };
    /// The reader wants 3D from a GPU that is only simulated.
    static ALLOWED: Cell<bool> = const { Cell::new(false) };
    /// Devices made so far.
    static MADE: Cell<u32> = const { Cell::new(0) };
    /// The device or the renderer is being made; its error, if that failed.
    static MAKING: Cell<bool> = const { Cell::new(false) };
    static BROKEN: RefCell<Option<String>> = const { RefCell::new(None) };
    static LAST_REQUEST: Cell<Option<(u64, bool, bool)>> = const { Cell::new(None) };
    static WORKER_HOME: Cell<bool> = const { Cell::new(false) };
    static WORKER_HANDHELD: Cell<bool> = const { Cell::new(false) };
    /// The page's copy of the worker's pack state.
    static MIRROR: RefCell<Packs> = RefCell::default();
    static ADAPTER: RefCell<String> = const { RefCell::new(String::new()) };
}
pub(super) fn software() -> bool { SOFTWARE.get() }
pub(in crate::body) fn adapter_info() -> String { ADAPTER.with_borrow(|s| s.clone()) }
/// Adds what is known about the device to a performance report.
pub(super) fn describe(facts: &mut Facts) {
    facts.edges = if edges() { EDGE_SAMPLES } else { 1 };
    facts.adapter = adapter_info();
    cpu::describe(facts);
    let bytes = GPU.with_borrow(|g| g.as_ref().map_or(0, |g| g.layers.iter().flatten().map(|l| l.vertices.size() + l.indices.size() + l.surface.as_ref().map_or(0, Buffer::size)).sum::<u64>()));
    facts.memory = [bytes as f32 / 1e6, super::guides::bytes() as f32 / 1e6];
    RAW.with_borrow(|raw| {
        let Some((dev, _)) = raw else { return };
        let limits = dev.limits();
        facts.features = format!("{:?}", dev.features());
        facts.limits = format!(
            "texture side {}, buffer {} MB, storage binding {} MB",
            limits.max_texture_dimension_2d,
            limits.max_buffer_size >> 20,
            limits.max_storage_buffer_binding_size >> 20
        );
    });
}
fn worker_thread() -> bool { !crate::is_window() }

/* ------------------------------- the page's side ------------------------------- */

pub(super) fn adapter(label: String, software: bool) {
    ADAPTER.set(label);
    SOFTWARE.set(software);
    crate::perf::mark("gpu-software", if software { 1. } else { 0. });
}
pub(super) fn mirror(packs: Packs) {
    MIRROR.set(packs);
    crate::perf::mark("body-packs", packs.resident.count_ones() as f64);
    crate::perf::mark("body-loading", if packs.loading { 1. } else { 0. });
}
/// A new worker has no packs. It is told what the view needs.
pub(super) fn worker_ready() {
    if let Some((mask, home, handheld)) = LAST_REQUEST.get() {
        link::send(&ToWorker::Packs { mask, home, handheld }, &[]);
    }
}
pub(super) fn worker_gone() {
    MIRROR.set(Packs::default());
}
pub(super) fn failed_detail() -> Option<&'static str> {
    let (view, failed) = MIRROR.with_borrow(|m| (m.view, m.failed));
    failed_detail_of(view, failed)
}
/// Bitmask of drawable packs only (no counter/cache invalidation noise). Label anchors
/// key on this so a failed/unrelated pack invalidation does not rescan the picking plane.
pub(super) fn resident_bits() -> u64 { MIRROR.with_borrow(|m| m.resident) }
pub(super) fn progress() -> Option<f32> { MIRROR.with_borrow(|m| m.progress) }
pub(super) fn downloading() -> bool { MIRROR.with_borrow(|m| m.downloading) }
/// The packs that a view needs. `scale`: pixels for a metre. From afar a group with middle models
/// does without its full ones. `cut`: a section, which shows inner sides.
pub(super) fn needs(mask: u64, scale: f32, cut: bool) -> u64 {
    if cut || cfg!(feature = "review") {
        return mask;
    }
    mesh::MIDDLE.iter().filter(|m| mask & (1 << m.0) != 0).fold(mask, |mask, m| {
        let full = if level::enough(mesh::MIDDLE_ERROR, scale) { 0 } else { 1 << m.0 };
        mask & !(1 << m.0) | full | 1 << m.1
    })
}
/// Tells the worker which packs the view needs. Returns whether all of them have arrived.
pub(super) fn request(mask: u64, home: bool, handheld: bool) -> bool {
    let wanted = (mask, home, handheld);
    if LAST_REQUEST.replace(Some(wanted)) != Some(wanted) {
        MIRROR.with_borrow_mut(|m| m.view = mask);
        link::connect();
        link::send(&ToWorker::Packs { mask, home, handheld }, &[]);
    }
    mask & !resident_bits() == 0
}

/* ------------------------------ the worker's side ------------------------------ */

/// The stage needs these packs.
pub(super) fn want(mask: u64, home: bool, handheld: bool) {
    WORKER_HOME.set(home);
    WORKER_HANDHELD.set(handheld);
    request_local(mask, home, handheld);
    post_worker_status();
}
pub(super) fn retry_local() {
    FAILED.set(0);
    invalidate();
    request_local(VIEW.get(), WORKER_HOME.get(), WORKER_HANDHELD.get());
    post_worker_status();
}
fn post_worker_status() {
    thread_local! { static SENT: Cell<Option<Packs>> = const { Cell::new(None) }; }
    let packs = Packs {
        resident: resident(),
        generation: RESIDENT.get(),
        failed: FAILED.get(),
        view: VIEW.get(),
        progress: progress_local(),
        loading: loading_local(),
        downloading: downloading_local(),
    };
    if SENT.replace(Some(packs)) != Some(packs) {
        worker::tell(&FromWorker::Packs(packs), &[]);
    }
}
fn idle() -> bool { worker::idle() }
pub(super) fn lost() -> bool { LOST.get() }
pub(super) fn is_current(dev: &Device) -> bool {
    RAW.with_borrow(|raw| raw.as_ref().is_some_and(|(d, _)| d == dev))
}
/// Drops the device and all that was made with it. The packs are downloaded again (from the
/// browser's cache).
pub(super) fn forget_device() {
    LOST.set(false);
    GPU.set(None);
    RAW.set(None);
    BROKEN.set(None);
    invalidate();
    request_local(VIEW.get(), WORKER_HOME.get(), WORKER_HANDHELD.get());
    post_worker_status();
}

/// Runs `make` once at a time; [`worker::wake`] is called when it is done.
fn make(make: impl Future<Output = Result<(), String>> + 'static) {
    if MAKING.replace(true) {
        return;
    }
    spawn_local(async move {
        if let Err(message) = make.await {
            BROKEN.set(Some(message));
        }
        MAKING.set(false);
        worker::wake();
    });
}
/// The worker's GPU device, or `None` while it is requested.
pub(super) fn device() -> Result<Option<(Device, Queue)>, Fault> {
    if let Some(message) = BROKEN.take() {
        return Err(Fault::Device(message));
    }
    let raw = RAW.with_borrow(Clone::clone);
    if raw.is_none() && (!SOFTWARE.get() || ALLOWED.get()) {
        make(async {
            RAW.set(create_raw_device().await?);
            Ok(())
        });
    }
    Ok(raw)
}

pub(super) enum Ready {
    Yes,
    /// The renderer's pipelines are compiling.
    Wait,
    /// None of the view's meshes is here yet.
    Empty,
}
/// Whether `job` can be drawn now. Starts what is missing. `calm`: no camera is moving.
pub(super) fn prepare(job: &BodyJob, calm: bool) -> Result<Ready, Fault> {
    let Some((dev, queue)) = device()? else { return Ok(Ready::Wait) };
    if GPU.with_borrow(Option::is_none) {
        make(async {
            let studio = Studio::new(dev, queue, edges()).await?;
            GPU.set(Some(studio));
            Ok(())
        });
        return Ok(Ready::Wait);
    }
    // Keep the same tier through a drag. A moving view without any geometry
    // can still accept its first upload.
    if calm || !drawable(job) {
        install_arrived();
    }
    if job.choice.mask != 0 && !drawable(job) {
        if !loading_local()
            && let Some(layer) = failed_detail_local()
        {
            return Err(Fault::View(format!("Could not load {layer}.")));
        }
        return Ok(Ready::Empty);
    }
    Ok(Ready::Yes)
}

/// One piece of a picture. Full-screen passes are cut into rectangles.
enum Piece {
    Geometry { draws: Vec<(usize, Range<u32>)>, first: bool },
    Contacts([u32; 4], bool),
    Lighting([u32; 4], bool),
    Present([u32; 4], bool),
    Copies,
}
impl Piece {
    fn load(&self) -> Load {
        let (pass, triangles, pixels) = match self {
            Self::Geometry { draws, .. } => ("geometry", draws.iter().map(|d| d.1.len() as u32 / 3).sum(), 0),
            Self::Contacts([_, _, w, h], _) => ("contacts", 0, w * h),
            Self::Lighting([_, _, w, h], _) => ("lighting", 0, w * h),
            Self::Present([_, _, w, h], _) => ("present", 0, w * h),
            Self::Copies => ("copies", 0, 0),
        };
        Load { pass, triangles, pixels }
    }
}
/// A picture of the atlas being drawn, in pieces that each take a short time.
pub(super) struct Painting {
    camera: Vec<u8>,
    table: Vec<u8>,
    finishing: Vec<u8>,
    size: [u32; 2],
    pieces: std::collections::VecDeque<Piece>,
    total: usize,
    targets: Rc<Targets>,
    eye: Eye,
    /// How the body moves in it.
    motion: living::Motion,
    grid: Option<[u32; 2]>,
    ids: Option<Readback>,
    /// The depths of exactly those cells, for the points of labels.
    depths: Option<Readback>,
    depth: Option<TextureView>,
    timed: bool,
    flight: Flight<Vec<Load>>,
}
impl Painting {
    /// `scale`: shaded points per pixel along each side. `t`: seconds on the living body's
    /// clock. `shift`: part of a pixel. `fine`: with the details of a view at rest. `period`: draw
    /// only what repeats after so many seconds.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn new(job: &BodyJob, size: [u32; 2], scale: f32, t: f64, shift: [f32; 2], fine: bool, ids: bool, period: Option<f32>) -> Self {
        GPU.with_borrow_mut(|gpu| gpu.as_mut().expect("prepared").plan(job, size, scale, t, shift, fine, ids, period))
    }
    pub(super) fn picture(&self) -> &Texture {
        &self.targets.textures[5]
    }
    pub(super) fn painted(&self) -> Painted {
        Painted { color: self.targets.out.clone(), size: self.size, depth: self.depth.clone(), camera: self.eye }
    }
    pub(super) fn timed(&self) -> bool {
        self.timed
    }
    /// The grid of structure ids, once it is back from the GPU, and a point on each structure.
    #[allow(clippy::type_complexity)]
    pub(super) async fn ids(&mut self, subject: u64) -> Result<Option<(Vec<u16>, [u32; 2], Vec<Seen>)>, Fault> {
        let Some(read) = self.ids.take() else { return Ok(None) };
        let size = read.size;
        let ids: Vec<u16> = read.bytes().await?.as_chunks::<2>().0.iter().map(|b| u16::from_le_bytes(*b)).collect();
        let Some(read) = self.depths.take() else { return Ok(Some((ids, size, vec![]))) };
        let depths: Vec<f32> = read.bytes().await?.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect();
        let Some(back) = self.eye.matrix.inverse() else { return Ok(Some((ids, size, vec![]))) };
        let cells: Vec<([f32; 3], f32)> = ids
            .iter()
            .enumerate()
            .map(|(i, &id)| {
                if id == 0 {
                    return ([0.; 3], 0.);
                }
                let [u, v] = [((i as u32 % size[0]) as f32 + 0.5) / size[0] as f32, ((i as u32 / size[0]) as f32 + 0.5) / size[1] as f32];
                let depth = depths.get(i).copied().unwrap_or(0.);
                let p = back.apply([u * 2. - 1., 1. - v * 2., depth, 1.]);
                let (segment, leaflet) = living::kind(usize::from(id) - 1);
                (if depth > 0. { living::rest([p[0], p[1], p[2]], segment, leaflet, &self.motion) } else { [f32::NAN; 3] }, f32::from(id))
            })
            .collect();
        thread_local! { static POINTS: RefCell<(u64, Vec<Seen>)> = const { RefCell::new((0, Vec::new())) }; }
        let points = POINTS.with_borrow_mut(|(last, points)| {
            if std::mem::replace(last, subject) != subject {
                points.clear();
            }
            *points = seen(&cells, size, points);
            points.clone()
        });
        Ok(Some((ids, size, points)))
    }
    /// Sends the next pieces, as many as fit into a step, and waits for the oldest on their way.
    pub(super) async fn step(&mut self, dev: &Device, queue: &Queue) -> Result<Slice, Fault> {
        while self.flight.has_room() && !self.pieces.is_empty() {
            let clock = Clock::get(dev);
            let mut enc = dev.create_command_encoder(&Default::default());
            let count = PIECES.with_borrow(|p| p.batch(self.pieces.iter().map(Piece::load), step_ms())).min(self.pieces.len());
            let loads: Vec<Load> = self.pieces.iter().take(count).map(Piece::load).collect();
            GPU.with_borrow_mut(|gpu| {
                let Some(gpu) = gpu.as_mut() else { return };
                gpu.load(self);
                let pieces: Vec<Piece> = self.pieces.drain(..count).collect();
                // Every pass writes its targets to memory, and reads them back to go on with them. With
                // several samples that can cost more than the drawing, so the geometry shares one.
                let passes: Vec<&[Piece]> = pieces.chunk_by(|a, b| matches!((a, b), (Piece::Geometry { .. }, Piece::Geometry { .. }))).collect();
                for (i, pass) in passes.iter().enumerate() {
                    gpu.draw(self, pass, &mut enc, clock.as_ref().and_then(|c| c.writes(i, passes.len())));
                }
            });
            self.flight.send(queue, enc, clock, loads);
        }
        let Some((ms, loads)) = self.flight.land().await? else { return Ok(Slice::Done(0.)) };
        if self.timed {
            PIECES.with_borrow_mut(|p| p.observe(&loads, ms));
        }
        let done = self.pieces.is_empty() && self.flight.is_empty();
        Ok(if done { Slice::Done(ms) } else { Slice::More(ms, 1. - self.pieces.len() as f32 / self.total as f32) })
    }
}

/// Rectangles of about `pixels` pixels that cover a picture.
fn tiles([w, h]: [u32; 2], pixels: u32) -> Vec<[u32; 4]> {
    let mut tiles = super::tiles::Tiles::new([w, h]);
    std::iter::from_fn(|| (!tiles.done()).then(|| tiles.next(pixels as f32))).collect()
}

/// Downloads at once: enough to keep the link busy, few enough that the first packs finish
/// early instead of all of them finishing late.
const MAX_INFLIGHT: u32 = 3;
fn loading_local() -> bool {
    downloading_local() || !ARRIVED.with_borrow(Vec::is_empty)
}
fn downloading_local() -> bool { INFLIGHT.get() != 0 }
fn invalidate() {
    RESIDENT.set(RESIDENT.get().wrapping_add(1));
}

fn failed_detail_of(view: u64, failed: u64) -> Option<&'static str> {
    let slot = (view & failed & !(SURVEYS | MIDDLES)).trailing_zeros() as usize;
    if slot == RESPIRATORY_CONTEXT { return LAYERS.get(7).map(|l| l.1); }
    mesh::model(slot)
        .and_then(|m| LAYERS.get(m.layer))
        .map(|l| l.1)
}
fn failed_detail_local() -> Option<&'static str> {
    failed_detail_of(VIEW.get(), FAILED.get())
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
/// The slot of a part that is not drawn.
const NOWHERE: u8 = u8::MAX;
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
/// Packs uploaded or downloaded and waiting for upload.
pub(super) fn resident() -> u64 {
    let uploaded = GPU.with_borrow(|g| g.as_ref().map_or(0, Studio::uploaded)) | cpu::packs();
    ARRIVED.with_borrow(|a| a.iter().fold(uploaded, |m, x| m | 1 << x.pack))
}
/// Whether the pack in `slot` holds a model of the part that this view may be drawn from.
fn stands(id: usize, slot: usize, ready: u64, job: &BodyJob) -> bool {
    if job.choice.colors[id] == 0 {
        return false;
    }
    let part = &catalog().parts[id - 1];
    let source = part.pack();
    if slot == RESPIRATORY_CONTEXT {
        return job.choice.mask & (1 << source) == 0;
    }
    if job.choice.mask & (1 << source) == 0 {
        return false;
    }
    // A cut shows the inner sides too, which the coarse models do not have.
    let coarse = part.primary() && job.view[8] == 0. && !cfg!(feature = "review") && slot == if part.overview() { HOME } else { SYSTEMS };
    slot == source || coarse || job.view[8] == 0. && mesh::middle(source) == Some(slot) || ready & (1 << source) == 0
}
/// Metres that the outline of a part may be off in the pack in `slot`: the limits of
/// `oculum-import` (`survey.rs`, `pack.rs`).
fn off(part: &super::Part, slot: usize) -> f32 {
    match slot {
        HOME if part.id == "FJ2810" => 0.000_5,
        HOME | SYSTEMS => 0.001_1,
        _ if MIDDLES & (1 << slot) != 0 => mesh::MIDDLE_ERROR,
        _ => {
            let size: f32 = (0..3).map(|k| (part.bounds[1][k] - part.bounds[0][k]).powi(2)).sum();
            (size.sqrt() * 0.000_4).clamp(0.000_015, 0.000_12)
        }
    }
}
/// The rule of the renderer without a GPU, where the coarse models are for moving views only.
fn show_as(id: usize, slot: usize, ready: u64, job: &BodyJob, coarse: bool) -> bool {
    let part = &catalog().parts[id - 1];
    let source = part.pack();
    if slot == RESPIRATORY_CONTEXT {
        return job.choice.mask & (1 << source) == 0;
    }
    job.choice.mask & (1 << source) != 0 && chosen(part, source, slot, ready, coarse && job.view[8] == 0. && job.view[3] > 0.135)
}
fn chosen(part: &super::Part, source: usize, slot: usize, ready: u64, survey: bool) -> bool {
    if survey && part.primary() && !cfg!(feature="review")
    {
        let tier=if part.overview() {HOME}else{SYSTEMS};
        if ready & (1<<tier)!=0 {return slot==tier;}
    }
    if ready & (1 << source) != 0 {
        return slot == source;
    }
    // The best of what is there, and never two of them.
    mesh::middle(source).filter(|m| ready & (1 << m) != 0).is_none_or(|m| slot == m)
}

fn drawable(job: &BodyJob) -> bool {
    let needs_solid = job.choice.colors[..job.choice.colors.len() / 2]
        .iter()
        .any(|&p| p != 0 && p & 0x8000_0000 == 0);
    GPU.with_borrow(|g| {
        g.as_ref().is_some_and(|g| {
            let ready = g.uploaded();
            g.layers.iter().enumerate().any(|(slot, layer)| {
                (job.choice.mask | SURVEYS | MIDDLES) & (1 << slot) != 0
                    && layer.as_ref().is_some_and(|layer| {
                        layer.ranges.iter().any(|&(id, _)| {
                            stands(id, slot, ready, job)
                                && (!needs_solid || job.choice.colors[id] & 0x8000_0000 == 0)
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
            if cpu::on() {
                hand_over();
                worker::wake();
            } else if GPU.with_borrow(Option::is_some) {
                install_arrived();
            }
            // The main thread only sends a pack plan when the desired mask changes.
            // After each arrival/failure advance the queue of the open view
            // here, otherwise the first in-flight batch would be the last one loaded.
            let view = VIEW.get();
            if view != 0 {
                request_local(view, WORKER_HOME.get(), WORKER_HANDHELD.get());
            }
        }
        invalidate();
        if worker_thread() { post_worker_status(); }
    });
}

/// Recompute the queue from the current view, never from an old navigation.
/// Only one mobile detail upload at a time bounds peak decompression memory.
fn request_local(mask: u64, home: bool, handheld: bool) -> bool {
    // The survey shows the whole body well at that size. On a metered connection the full models
    // wait until the reader comes closer or opens a system.
    let mask = if home && resident() & (1 << HOME) != 0 && crate::web::metered() { 0 } else { mask };
    if idle() && LOST.replace(false) {
        GPU.set(None);
        RAW.with_borrow_mut(|r| *r = None);
        invalidate();
    }
    let prev = VIEW.replace(mask);
    FAILED.set(FAILED.get() & !(mask & !prev));
    if handheld && mask != prev {
        trim(mask, HANDHELD_SPARE);
    }
    // Without its middle models a group needs the full ones.
    let mask = mesh::MIDDLE.iter().filter(|m| mask & FAILED.get() & (1 << m.1) != 0).fold(mask, |mask, m| mask | 1 << m.0);
    VIEW.set(mask);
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
    // Small, and good enough from afar: before everything else.
    for (_, slot, _) in mesh::MIDDLE {
        if mask & !available & (1 << slot) != 0 && INFLIGHT.get().count_ones() < limit {
            start(slot);
        }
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
        .filter(|m| m.primary && super::OVERVIEW_MASK & (1 << m.layer) == 0 && mesh::middle(m.slot).is_none())
        .fold(0, |mask, m| mask | (1 << m.slot))
}

/// See [`ALLOWED`].
pub(super) fn allow(yes: bool) {
    if ALLOWED.replace(yes) != yes && yes {
        worker::wake();
    }
}
thread_local! {
    static NONE: Cell<bool> = const { Cell::new(false) };
    /// When devices were lost.
    static LOSSES: RefCell<Vec<f64>> = const { RefCell::new(vec![]) };
}
/// The page knows that no GPU works.
pub(super) fn without() {
    NONE.set(true);
}
/// The worker has found out itself.
fn fell() {
    without();
    cpu::start();
    stage::adapter(Adapter::None);
    worker::tell(&FromWorker::Fell, &[]);
    worker::wake();
}
/// A device that does not come at all, in ms.
const SILENCE: i32 = 15_000;
/// `None`: the GPU is simulated, and nobody asked for it.
async fn create_raw_device() -> Result<Option<(Device, Queue)>, String> {
    if NONE.get() {
        cpu::start();
        stage::adapter(Adapter::None);
        return Err("there is no GPU that works".into());
    }
    let mut desc = InstanceDescriptor::new_without_display_handle();
    desc.backends = Backends::BROWSER_WEBGPU;
    let instance = Instance::new(desc);
    // Only laptops with two GPUs know a difference. On battery the browser decides.
    let strong = RequestAdapterOptions { power_preference: PowerPreference::HighPerformance, ..Default::default() };
    let adapter = match instance.request_adapter(&strong).await {
        Ok(adapter) => Ok(adapter),
        Err(_) => instance.request_adapter(&Default::default()).await,
    };
    let adapter = adapter.map_err(|e| {
            cpu::start();
            stage::adapter(Adapter::None);
            e.to_string()
        })?;
    let info = adapter.get_info();
    let name = info.name.to_ascii_lowercase();
    // Only real software adapters use the compact static fallback. Never infer
    // software from masked description or an 8192 texture limit: many hardware
    // GPUs report those and must keep the sharp full-resolution path.
    let software = info.device_type == DeviceType::Cpu
        || name.contains("swiftshader") || name.contains("llvmpipe")
        || name.contains("software") || name.contains("subzero");
    SOFTWARE.set(software);
    let label = format!("{} · {:?} · {:?}", info.name, info.device_type, info.backend);
    ADAPTER.set([label.as_str(), &info.driver, &info.driver_info].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" · "));
    if software {
        cpu::start();
    }
    worker::tell(&FromWorker::Adapter { label, software }, &[]);
    stage::adapter(if software { Adapter::Software } else { Adapter::Hardware });
    if software && !ALLOWED.get() {
        return Ok(None);
    }
    let asked = Rc::new(Cell::new(true));
    let still = asked.clone();
    spawn_local(async move {
        crate::web::sleep(SILENCE).await;
        if still.get() {
            fell();
        }
    });
    let made = adapter
        .request_device(&DeviceDescriptor {
            // Timestamps measure drawing without compiling and queueing.
            required_features: adapter.features() & Features::TIMESTAMP_QUERY,
            ..Default::default()
        })
        .await;
    asked.set(false);
    let (dev, queue) = made.map_err(|e| e.to_string())?;
    // A lost device (driver reset, memory pressure) is replaced at the next step.
    let number = MADE.get() + 1;
    MADE.set(number);
    dev.set_device_lost_callback(move |_, _| {
        // One that has been replaced already is of no interest.
        if MADE.get() == number {
            LOST.set(true);
            // One after the other: the next one would not last either.
            let last = LOSSES.with_borrow_mut(|l| {
                l.push(worker::wall());
                l.len().checked_sub(3).map(|i| l[i])
            });
            if last.is_some_and(|at| worker::wall() - at < 20_000.) {
                fell();
            }
            worker::device_lost();
        }
    });
    // Without this, WebGPU drops a wrong submission in silence, and pieces of pictures are missing.
    dev.on_uncaptured_error(std::sync::Arc::new(|e: Error| {
        web_sys::console::error_1(&format!("GPU: {}", e.to_string().chars().take(600).collect::<String>()).into());
        crate::perf::mark("gpu-error", 1.);
    }));
    Ok(Some((dev, queue)))
}
/// Tubes above this width (m) are never thinner than a pixel, not even with the whole body in view.
const TUBE: f32 = 0.006;
/// The layer of muscles, tendons and bands.
const MUSCLES: usize = 1;
impl Studio {
    /// Notes how thick the thin tubes of a pack are.
    fn measure(&mut self, mesh: &Mesh, layout: &Layout, coarse: bool) {
        if self.samples == 1 {
            return;
        }
        let copy;
        let data: &[u8] = match mesh {
            Mesh::Js(b) => {
                copy = b.to_vec();
                &copy
            }
            Mesh::Wasm(b) => b,
        };
        let (vertices, indices) = (&data[layout.vertices.clone()], &data[layout.indices.clone()]);
        for (id, range) in &layout.draws {
            // Coarse models say it only until the full ones are here.
            if self.widths.get(*id).is_none_or(|w| coarse && *w > 0) {
                continue;
            }
            let part = indices.get(range.start as usize * 4..range.end as usize * 4);
            // A thin sheet of tendon is no tube: it would be widened and fade.
            let fibrous = id.checked_sub(1).and_then(|i| catalog().parts.get(i)).is_some_and(|p| p.layer == MUSCLES);
            let width = part.and_then(|part| if fibrous { mesh::string(vertices, part) } else { mesh::width(vertices, part) }).filter(|w| *w < TUBE);
            self.widths[*id] = width.map_or(0, |w| (w / 2e-5).round().clamp(1., 65_535.) as u16);
        }
    }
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

/// A file of this build, unpacked. The loader retries, and refuses content from another build.
async fn load(path: &str, expected: Option<usize>) -> Result<Mesh, String> {
    let data = crate::web::load(path, "gzip").await?;
    let size = data.length() as usize;
    if size > 256 * 1024 * 1024 || expected.is_some_and(|n| n != size) {
        return Err("unexpected size".into());
    }
    Ok(Mesh::Js(data))
}

/// Every file of a model, most important region first, in the order the renderer needs them. The
/// loader has checked each one against the file list of this build.
async fn load_model(m: &mesh::Model) -> Result<(Mesh, Layout, Option<Mesh>), String> {
    let files = m.files();
    if let [file] = files {
        let mut mesh = load(file.mesh.path, Some(file.mesh.raw)).await?;
        if m.id_base != 0 {
            let mut data = mesh.into_vec();
            m.rebase(&mut data).ok_or("invalid ids")?;
            mesh = Mesh::Wasm(data);
        }
        let surface = match &file.surface {
            Some(s) => load(s.path, Some(s.raw)).await.ok(),
            None => None,
        };
        return Ok((mesh, file.layout(), surface));
    }
    let mut order: Vec<usize> = (0..files.len()).collect();
    order.sort_by_key(|&i| files[i].priority);
    let mut pieces = vec![Vec::new(); files.len()];
    let mut surfaces = vec![Vec::new(); files.len()];
    for i in order {
        let file = &files[i];
        pieces[i] = load(file.mesh.path, Some(file.mesh.raw)).await?.into_vec();
        let surface = match &file.surface {
            Some(s) => load(s.path, Some(s.raw)).await.ok().map(Mesh::into_vec),
            None => None,
        };
        surfaces[i] = surface.unwrap_or_else(|| NEUTRAL_SURFACE.repeat(file.vertices));
    }
    let (mut data, layout) = m.join(&pieces).ok_or("invalid layout")?;
    m.rebase(&mut data).ok_or("invalid ids")?;
    let surface = files.iter().any(|f| f.surface.is_some()).then(|| Mesh::Wasm(surfaces.concat()));
    Ok((Mesh::Wasm(data), layout, surface))
}

async fn fetch_pack(pack: usize) -> Result<Arrival, String> {
    if let Some(model) = mesh::model(pack) {
        let (mesh, layout, surface) = load_model(model).await.map_err(|e| format!("{}: {e}", model.file))?;
        return Ok(Arrival { pack, layout, mesh, surface });
    }
    let path = match pack {
        RESPIRATORY_CONTEXT => "anatomy/respiratory-context.mesh",
        HOME => "anatomy/survey-home.mesh",
        SYSTEMS => "anatomy/survey-systems.mesh",
        _ => mesh::MIDDLE.iter().find(|m| m.1 == pack).ok_or_else(|| format!("Unknown model {pack}"))?.2,
    };
    let failed = |reason: String| format!("{path}: {reason}");
    let mut data = load(path, None).await.map_err(failed)?.into_vec();
    // The home survey is published in a smaller form (scripts/build.ts).
    if let Some(whole) = mesh::compact::unpack(&data) {
        data = whole;
    }
    let layout = mesh::survey(&data, catalog().parts.len()).ok_or_else(|| failed("invalid layout".into()))?;
    Ok(Arrival { pack, layout, mesh: Mesh::Wasm(data), surface: None })
}
/// Most geometry kept on a phone or tablet besides what the view shows, in bytes.
const HANDHELD_SPARE: usize = 72 * 1024 * 1024;
/// Free models of earlier views when they take more than `spare` bytes, the largest first. Their
/// files stay in the browser's store, so coming back does not download them again.
fn trim(view: u64, spare: usize) {
    let mut old: Vec<_> = mesh::MODELS
        .iter()
        .filter(|m| resident() & !(view | SURVEYS) & (1 << m.slot) != 0)
        .map(|m| (m.bytes(), m.slot))
        .collect();
    old.sort_unstable();
    let mut total: usize = old.iter().map(|(bytes, _)| bytes).sum();
    let mut freed = false;
    while total > spare
        && let Some((bytes, slot)) = old.pop()
    {
        total -= bytes;
        ARRIVED.with_borrow_mut(|a| a.retain(|x| x.pack != slot));
        freed |= cpu::on();
        cpu::forget(slot);
        GPU.with_borrow_mut(|g| {
            if let Some(layer) = g.as_mut().and_then(|g| g.layers[slot].take()) {
                layer.vertices.destroy();
                layer.indices.destroy();
                if let Some(surface) = layer.surface {
                    surface.destroy();
                }
                freed = true;
            }
        });
    }
    if freed {
        crate::perf::mark("body-trim", total as f64);
        invalidate();
    }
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
            g.measure(&mesh, &layout, SURVEYS & (1 << i) != 0);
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
/// Marks meshes that straddle a static section. A visible backface alone can also mean an open
/// mesh. Uses a spare pose bit of a copy of the colours. Returns the normal of an oblique cut.
fn mark_cut(job: &BodyJob, colors: &mut [u32]) -> [f32; 3] {
    let plane = job.view[8] as i32;
    let slope = match job.heart() {
        Some(view) if plane == 3 => [view.cut_slope[0], view.cut_slope[1], 1.],
        _ => [0.; 3],
    };
    if plane != 0 && job.view[16] == 0.0 {
        let axis = plane.unsigned_abs() as usize - 1;
        let cut = job.view[7];
        for (paint, part) in colors[1..].iter_mut().zip(&catalog().parts) {
            let crosses = if slope[2] != 0.0 {
                let [a, b] = part.bounds.map(|p| p[2] - cut + slope[0] * (p[0] - job.view[0]) + slope[1] * (p[1] - job.view[1]));
                a < 0.0 && b > 0.0
            } else {
                part.bounds[0][axis] < cut && cut < part.bounds[1][axis]
            };
            if *paint != 0 && crosses {
                *paint |= 0x4000_0000;
            }
        }
    }
    slope
}

/* ----------------------- for the renderer without a GPU (`cpu`) ----------------------- */

/// The colours of a job with its cut parts marked, and the normal of an oblique cut.
pub(super) fn words(job: &BodyJob) -> (Vec<u32>, [f32; 3]) {
    let mut colors = job.choice.colors.clone();
    let slope = mark_cut(job, &mut colors);
    (colors, slope)
}
/// What to draw for a job, from the packs that are here. `fine`: from the full models.
pub(super) fn spans(job: &BodyJob, colors: &[u32], fine: bool) -> Vec<oculum_soft::Span> {
    let ready = cpu::packs();
    let mut out = vec![];
    for pack in (0..64).filter(|slot| (ready & (job.choice.mask | SURVEYS | MIDDLES)) >> slot & 1 == 1) {
        cpu::draws_of(pack, |part, indices| {
            if colors[part] != 0 && show_as(part, pack, ready, job, !fine) {
                out.push(oculum_soft::Span { pack, part, indices });
            }
        });
    }
    out
}
/// Downloaded packs go to the renderer without a GPU.
pub(super) fn hand_over() {
    for Arrival { pack, layout, mesh, .. } in ARRIVED.take() {
        cpu::keep(pack, oculum_soft::Pack::new(mesh.into_vec(), layout));
        invalidate();
    }
}
/// Why nothing of a job can be drawn, unless something is still on its way.
pub(super) fn missing(job: &BodyJob) -> Option<String> {
    let layer = failed_detail_of(job.choice.mask, FAILED.get()).filter(|_| !loading_local())?;
    Some(format!("Could not load {layer}."))
}

thread_local! {
    /// Several samples for the edges of structures. `?edges=off` in the address turns them off.
    static EDGES: Cell<bool> = const { Cell::new(true) };
}
pub(super) fn edges() -> bool {
    EDGES.get()
}
/// Said by the page before anything is drawn.
pub(super) fn set_edges(on: bool) {
    EDGES.set(on);
}
impl Studio {
    /// The slot that each part is drawn from, by part id, or `NOWHERE`. `rows`: pixels of the
    /// finished picture from top to bottom. `full`: the planner asks for the full models. Only groups
    /// with middle models follow outline and budget; the others never get coarse because of these.
    fn levels(&self, job: &BodyJob, rows: u32, full: bool) -> Vec<u8> {
        let v = &job.view;
        let shot = level::Shot {
            pose: [v[0], v[1], v[2], v[3], v[4], v[5], v[12], v[13]],
            aspect: v[6],
            rows: rows as f32,
            // Breathing and the female shape carry a part by less; a movement anywhere.
            moves: if v[16] == 0. && !job.choice.walk { 0.03 } else { f32::INFINITY },
        };
        let ready = self.uploaded();
        let mut models: Vec<Vec<level::Model>> = vec![vec![]; job.choice.colors.len() / 2];
        for (slot, layer) in self.layers.iter().enumerate() {
            let Some(layer) = layer.as_ref().filter(|_| (job.choice.mask | SURVEYS | MIDDLES) & (1 << slot) != 0) else { continue };
            for (id, span) in &layer.ranges {
                if stands(*id, slot, ready, job) {
                    let part = &catalog().parts[id - 1];
                    if shot.sees(part.bounds) {
                        models[*id].push(level::Model { slot: slot as u8, triangles: span.len() as u32 / 3, error: off(part, slot) });
                    }
                }
            }
        }
        // A software adapter needs many seconds for the full models.
        let budget = if SOFTWARE.get() { level::TRIANGLES / 5 } else if WORKER_HANDHELD.get() { level::TRIANGLES / 2 } else { level::TRIANGLES };
        let mut slots = vec![NOWHERE; models.len()];
        let coarse = !full && v[8] == 0. && v[3] > 0.135;
        let mut group: Vec<(usize, Vec<level::Model>)> = vec![];
        for (id, models) in models.into_iter().enumerate().filter(|m| !m.1.is_empty()) {
            if mesh::middle(catalog().parts[id - 1].pack()).is_some() {
                group.push((id, models));
                continue;
            }
            let survey = models.iter().find(|m| coarse && SURVEYS & (1 << m.slot) != 0);
            let best = survey.or_else(|| models.iter().min_by(|a, b| a.error.total_cmp(&b.error)));
            slots[id] = best.map_or(NOWHERE, |m| m.slot);
        }
        let (ids, models): (Vec<usize>, Vec<_>) = group.into_iter().unzip();
        for (id, slot) in ids.into_iter().zip(level::choose(&models, shot.scale(), budget).0) {
            slots[id] = slot.unwrap_or(NOWHERE);
        }
        slots
    }
    fn uploaded(&self) -> u64 {
        self.layers
            .iter()
            .enumerate()
            .filter(|(_, l)| l.is_some())
            .fold(0u64, |m, (i, _)| m | 1 << i)
    }
    async fn new(dev: Device, queue: Queue, edges: bool) -> Result<Self, String> {
        let samples = if edges { EDGE_SAMPLES } else { 1 };
        let module = dev.create_shader_module(ShaderModuleDescriptor {
            label: Some("Anatomy studio"),
            source: ShaderSource::Wgsl(variant(concat!(include_str!("legibility.wgsl"), "\n", include_str!("model.wgsl")), edges).into()),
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
                    Some(if mesh { TextureFormat::R16Uint } else { TextureFormat::R32Uint }.into()),
                    Some(TextureFormat::Rgba8Unorm.into()),
                ];
                compile(&dev, &RenderPipelineDescriptor {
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
                    multisample: MultisampleState { count: if mesh { samples } else { 1 }, ..Default::default() },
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
        let ids = sampled_pass(&dev, "ids_fs", TextureFormat::R16Uint, false);
        let distance = sampled_pass(&dev, "depth_fs", TextureFormat::R32Float, edges);
        // All of them compile side by side.
        let (geometry, geometry_plain, contacts) = (geometry.await?, geometry_plain.await?, contacts.await?);
        let (lighting, present) = (lighting.await?, present.await?);
        let (ids, distance) = (ids.await?, distance.await?);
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
        Ok(Self {
            samples,
            widths: vec![0; super::material::assignments().len()],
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
            ids,
            distance,
            camera,
            finishing,
            colors: None,
            targets: Vec::new(),
            layers: std::array::from_fn(|_| None),
            used: false,
            last: ((0, 0), 0),
        })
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
    /// The target set for this size. The least recently used one goes when there are too many.
    fn targets(&mut self, inner: (u32, u32), outer: (u32, u32)) -> Rc<Targets> {
        if let Some(i) = self.targets.iter().position(|t| t.inner == inner && t.outer == outer) {
            let set = self.targets.remove(i);
            self.targets.insert(0, set.clone());
            return set;
        }
        self.targets.truncate(TARGET_SETS - 1);
        let texture = |format, (width, height): (u32, u32), usage, sample_count| {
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
                sample_count,
                usage,
                view_formats: &[],
            })
        };
        let pass = TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING;
        let delivered = pass | TextureUsages::COPY_SRC;
        let textures = vec![
            texture(TextureFormat::Rgba8Unorm, inner, pass, self.samples),
            texture(TextureFormat::Depth32Float, inner, pass, self.samples),
            texture(TextureFormat::Rg8Unorm, inner, pass, 1),
            texture(TextureFormat::Rgba8Unorm, inner, pass, 1),
            // Keys of what covers a sample, below 0x8000 a structure (`part_of`).
            texture(TextureFormat::R16Uint, inner, pass, self.samples),
            texture(TextureFormat::Rgba8Unorm, outer, delivered, 1),
            texture(TextureFormat::R32Uint, outer, delivered, 1),
            texture(TextureFormat::Rgba8Unorm, inner, pass, self.samples),
        ];
        let view = |i: usize| textures[i].create_view(&Default::default());
        let [normal, depth, contacts, lit, ids, out, out_ids, surface]: [TextureView; 8] = std::array::from_fn(view);
        let colors = self.colors.as_ref().unwrap();
        let entry = |binding, resource| BindGroupEntry { binding, resource };
        let bound = |v| BindingResource::TextureView(v);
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
                &[cam(), entry(2, bound(&normal)), entry(4, bound(&depth))],
            ),
            group(
                &self.lighting,
                &[
                    cam(),
                    table(),
                    entry(2, bound(&normal)),
                    entry(3, bound(&ids)),
                    entry(4, bound(&depth)),
                    entry(6, bound(&contacts)),
                    entry(10, bound(&surface)),
                    entry(11, self.materials.as_entire_binding()),
                ],
            ),
            group(
                &self.present,
                &[
                    cam(),
                    table(),
                    entry(3, bound(&ids)),
                    entry(7, bound(&lit)),
                    entry(9, self.finishing.as_entire_binding()),
                ],
            ),
        ];
        let set = Rc::new(Targets { inner, outer, textures, normal, depth, contacts, lit, ids, out, out_ids, surface, groups });
        self.targets.insert(0, set.clone());
        set
    }
    #[allow(clippy::too_many_arguments)]
    fn plan(&mut self, job: &BodyJob, size: [u32; 2], scale: f32, t: f64, shift: [f32; 2], fine: bool, want_ids: bool, period: Option<f32>) -> Painting {
        let mut colors = job.choice.colors.clone();
        debug_assert!(colors.len() / 2 < 0x7ffd, "a key of 15 bits for each structure");
        let max = self.dev.limits().max_texture_dimension_2d.min(quality::MAX_SIDE);
        let [width, height] = size.map(|v| v.clamp(1, max));
        let inner = quality::shaded(width, height, scale, max);
        let eye = {
            let v = &job.view;
            reproject::body([v[0], v[1], v[2], v[3], v[4], v[5], v[12], v[13]], v[6])
        };
        let mut view = job.view;
        view[12] += shift[0] * 2. / width as f32;
        view[13] += shift[1] * 2. / height as f32;
        view[14] = if fine { 1. } else { 0. };
        view[20] = t as f32;
        view[21] = super::breath_at(t);
        if let Some(period) = period {
            // `idle.w` in model.wgsl: slow swaying never repeats.
            view[23] *= 2.;
            if period < super::BREATH - 0.01 {
                view[21] = super::BREATH_REST;
            }
        }
        if job.choice.walk {
            view[17] = (t as f32 / super::STRIDE + 0.75).fract();
        }
        let motion = living::Motion {
            female: view[22],
            breathing: view[23],
            t: view[20],
            breath: view[21],
            beat: job.heart().map_or(0., |_| (oculum_physiology::HEART_RATE_BPM / 60.) as f32),
            stride: job.choice.walk.then_some(view[17]),
        };
        let plane = job.view[8] as i32;
        // On the intact globe shade the iris through the corneal envelope. Keep
        // the isolated cornea and any cut section in their own tissue colours.
        if plane == 0 && job.view[11] == 0.0 {
            for &i in super::material::group("sensory:cornea") {
                if colors[i + 1] != 0x9caeb3 {
                    continue;
                }
                let side = catalog().parts[i].bounds[0][0].signum();
                if super::material::group("sensory:iris").iter().any(|&iris| {
                    colors[iris + 1] == 0x916337 && catalog().parts[iris].bounds[0][0].signum() == side
                }) {
                    colors[i + 1] = 0x9caeb4;
                }
            }
        }
        let stride = colors.len() / 2;
        let coverage = super::material::group("lung:lobes").iter().any(|&i| {
            colors[i + 1] == 0xd98b86 && colors[stride + i + 1] == 0.75f32.to_bits()
        });
        let heart = job.heart();
        let slope = mark_cut(job, &mut colors);
        let section = [slope[0], slope[1], slope[2], heart.map_or(0., |_| (oculum_physiology::HEART_RATE_BPM / 60.0) as f32)];
        let mut table: Vec<u8> = colors
            .iter()
            .copied()
            .chain(super::material::assignments().iter().enumerate().map(|(i, word)| word | u32::from(self.widths.get(i).copied().unwrap_or(0)) << 12))
            .flat_map(u32::to_le_bytes)
            .collect();
        for id in &job.choice.dimmed {
            table[(colors.len() + id) * 4 + 3] |= 0x80;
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
            self.targets.clear();
        }
        let frame = [inner.0 as f32, inner.1 as f32, height as f32, THIN_GROWTH];
        let camera: Vec<u8> = view
            .into_iter()
            .chain(frame)
            .chain(job.choice.mood)
            .chain(section)
            .flat_map(f32::to_le_bytes)
            .collect();
        debug_assert_eq!(camera.len(), VIEW_FLOATS * 4);
        let finishing: Vec<u8> = [
            width as f32,
            height as f32,
            if job.dither { 1.0 } else { 0.0 },
            job.vignette.max(0.0),
            0.0,
            job.grain.max(0.0),
            if coverage { 1.0 } else { 0.0 },
            0.0,
        ]
        .into_iter()
        .chain(job.contrast)
        .flat_map(f32::to_le_bytes)
        .collect();
        let targets = self.targets(inner, (width, height));
        let [triangles, pixels] = PIECES.with_borrow(|p| p.limits(step_ms(), 0));
        let mut pieces = std::collections::VecDeque::new();
        // Skip hidden meshes and join adjacent visible ranges, then cut them into pieces.
        let (mut draws, mut room) = (Vec::new(), triangles * 3);
        let (ready, levels) = (self.uploaded(), self.levels(job, height, fine && !SOFTWARE.get()));
        let geometry = |draws: &mut Vec<(usize, Range<u32>)>, pieces: &mut std::collections::VecDeque<Piece>| {
            pieces.push_back(Piece::Geometry { draws: std::mem::take(draws), first: pieces.is_empty() });
        };
        for (i, layer) in self.layers.iter().enumerate() {
            let Some(layer) = layer.as_ref().filter(|_| (job.choice.mask | SURVEYS | MIDDLES) & (1 << i) != 0) else { continue };
            let mut spans: Vec<Range<u32>> = Vec::new();
            for (_, span) in layer.ranges.iter().filter(|(id, _)| levels[*id] == i as u8) {
                match spans.last_mut() {
                    Some(last) if last.end == span.start => last.end = span.end,
                    _ => spans.push(span.clone()),
                }
            }
            for mut span in spans {
                while !span.is_empty() {
                    let part = span.start..span.end.min(span.start + room);
                    room -= part.len() as u32;
                    span.start = part.end;
                    draws.push((i, part));
                    if room == 0 {
                        geometry(&mut draws, &mut pieces);
                        room = triangles * 3;
                    }
                }
            }
        }
        if !draws.is_empty() || pieces.is_empty() {
            geometry(&mut draws, &mut pieces);
        }
        let inside = tiles([inner.0, inner.1], pixels);
        pieces.extend(inside.iter().enumerate().map(|(i, t)| Piece::Contacts(*t, i == 0)));
        pieces.extend(inside.iter().enumerate().map(|(i, t)| Piece::Lighting(*t, i == 0)));
        pieces.extend(tiles([width, height], pixels).iter().enumerate().map(|(i, t)| Piece::Present(*t, i == 0)));
        pieces.push_back(Piece::Copies);
        Painting {
            camera,
            table,
            finishing,
            size: [width, height],
            total: pieces.len(),
            pieces,
            targets,
            eye,
            motion,
            grid: job.ids.filter(|_| want_ids),
            ids: None,
            depths: None,
            depth: None,
            flight: Flight::default(),
            // Textures of a new size and meshes that have just arrived would count as drawing.
            timed: std::mem::replace(&mut self.used, true) && std::mem::replace(&mut self.last, (inner, ready)) == (inner, ready),
        }
    }
    /// Another picture may have been drawn since the last piece.
    fn load(&self, p: &Painting) {
        self.queue.write_buffer(&self.camera, 0, &p.camera);
        self.queue.write_buffer(self.colors.as_ref().unwrap(), 0, &p.table);
        self.queue.write_buffer(&self.finishing, 0, &p.finishing);
    }
    /// Several pieces only if all of them are geometry.
    fn draw(&self, p: &mut Painting, pieces: &[Piece], encoder: &mut CommandEncoder, timing: Option<RenderPassTimestampWrites>) {
        let t = p.targets.clone();
        let (pipe, group, outputs, rect, first): (_, _, &[&TextureView], _, _) = match &pieces[0] {
            Piece::Geometry { first, .. } => (&self.geometry, 0, &[&t.normal, &t.ids, &t.surface], None, *first),
            Piece::Contacts(rect, first) => (&self.contacts, 1, &[&t.contacts], Some(rect), *first),
            Piece::Lighting(rect, first) => (&self.lighting, 2, &[&t.lit], Some(rect), *first),
            Piece::Present(rect, first) => (&self.present, 3, &[&t.out, &t.out_ids], Some(rect), *first),
            Piece::Copies => return self.copies(p, &t, encoder, timing),
        };
        let (color, depth) = if first { (LoadOp::Clear(Color::TRANSPARENT), LoadOp::Clear(1.0)) } else { (LoadOp::Load, LoadOp::Load) };
        let targets: Vec<_> = outputs
            .iter()
            .map(|&view| {
                Some(RenderPassColorAttachment { view, depth_slice: None, resolve_target: None, ops: Operations { load: color, store: StoreOp::Store } })
            })
            .collect();
        let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
            color_attachments: &targets,
            depth_stencil_attachment: rect.is_none().then_some(RenderPassDepthStencilAttachment {
                view: &t.depth,
                depth_ops: Some(Operations { load: depth, store: StoreOp::Store }),
                stencil_ops: None,
            }),
            timestamp_writes: timing,
            ..Default::default()
        });
        pass.set_pipeline(pipe);
        pass.set_bind_group(0, &t.groups[group], &[]);
        if let Some(&[x, y, w, h]) = rect {
            pass.set_scissor_rect(x, y, w, h);
            pass.draw(0..3, 0..1);
            return;
        }
        let mut bound = usize::MAX;
        let draws = pieces.iter().flat_map(|p| if let Piece::Geometry { draws, .. } = p { draws.as_slice() } else { &[] });
        for (i, span) in draws {
            // A pack can have been replaced since the picture was planned.
            let Some(layer) = self.layers[*i].as_ref().filter(|l| u64::from(span.end) * 4 <= l.indices.size()) else { continue };
            if bound != *i {
                bound = *i;
                // Both geometry pipelines share one layout, so the bind group stays valid.
                let (pipe, surface) = layer.surface.as_ref().map_or((&self.geometry_plain, &self.neutral), |s| (&self.geometry, s));
                pass.set_pipeline(pipe);
                pass.set_vertex_buffer(1, surface.slice(..));
                pass.set_vertex_buffer(0, layer.vertices.slice(..));
                pass.set_index_buffer(layer.indices.slice(..), IndexFormat::Uint32);
            }
            pass.draw_indexed(span.clone(), 0, 0..1);
        }
    }
    /// The small copies of a finished picture: depths, and ids if the page needs new ones.
    fn copies(&self, p: &mut Painting, t: &Targets, encoder: &mut CommandEncoder, mut timing: Option<RenderPassTimestampWrites>) {
        let mut copy = |pipe: &RenderPipeline, format, size: [u32; 2], binding, view, extra| {
            let out = texture(&self.dev, format, size, TextureUsages::RENDER_ATTACHMENT | extra);
            let bind = self.dev.create_bind_group(&BindGroupDescriptor {
                label: None,
                layout: &pipe.get_bind_group_layout(0),
                entries: &[BindGroupEntry { binding, resource: BindingResource::TextureView(view) }],
            });
            whole_pass(encoder, &out.create_view(&Default::default()), pipe, &bind, timing.take());
            out
        };
        let cells = p.size.map(|v| v.div_ceil(DEPTH_CELL).clamp(8, 400));
        let depth = copy(&self.distance, TextureFormat::R32Float, cells, 1, &t.depth, TextureUsages::TEXTURE_BINDING);
        p.depth = Some(depth.create_view(&Default::default()));
        if let Some(size) = p.grid.map(|size| size.map(|v| v.clamp(1, 1024))) {
            let ids = copy(&self.ids, TextureFormat::R16Uint, size, 0, &t.out_ids, TextureUsages::COPY_SRC);
            // A coarser grid would give the edge of one structure the depth of its neighbour.
            let depths = copy(&self.distance, TextureFormat::R32Float, size, 1, &t.depth, TextureUsages::COPY_SRC);
            p.ids = Some(Readback::new(&self.dev, encoder, &ids, size, 2));
            p.depths = Some(Readback::new(&self.dev, encoder, &depths, size, 4));
        }
    }
}
