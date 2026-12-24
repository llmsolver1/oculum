//! The render worker. One GPU device, one loop: do one short step of the most useful thing,
//! wait until the GPU is done, look again. The stage goes first; previews and compiling ahead
//! use what it leaves.
//!
//! The GPU is shared with the page, so a worker alone does not keep the page fluid; short
//! steps do. Each takes about [`step_ms`], and two are under way at a time ([`Flight`]).
use super::{
    cpu, gpu, guides,
    flight::{IN_FLIGHT, Meter, patience, patience_to_compile},
    jobs::{Id, Queue},
    live, march, stage,
    wire::*,
};
use js_sys::Uint32Array;
use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    rc::Rc,
    sync::{Arc, Mutex, Weak},
    task::{Poll, Waker},
};
use wasm_bindgen::{JsCast, JsValue, prelude::*};
use wasm_bindgen_futures::spawn_local;
use web_sys::DedicatedWorkerGlobalScope;
use wgpu::*;

/// GPU time one submission should take.
pub(super) fn step_ms() -> f32 {
    super::tiles::step_ms(gpu::software())
}
/// How often a busy worker says that it is alive.
const PULSE_MS: i32 = 1_000;

/// Why a step failed.
pub(super) enum Fault {
    /// The device or the renderer: a new device may help.
    Device(String),
    /// This view only, such as a mesh that could not be downloaded.
    View(String),
}
/// What one submission of a picture did, with its GPU time.
pub(super) enum Slice {
    /// Something is still being prepared; [`wake`] is called when it is ready.
    Wait(Phase),
    /// The share of the picture that is finished.
    More(f32, f32),
    Done(f32),
}
/// What the stage did with its turn.
pub(super) enum Did {
    Worked(Phase),
    /// Waits for [`wake`].
    Wait(Phase),
    /// Nothing to do for so many ms.
    Later(f64),
    Nothing,
}

thread_local! {
    static QUEUE: RefCell<Queue<Option<Work>>> = const { RefCell::new(Queue::new()) };
    /// What the atlas views show.
    static CHOICE: RefCell<Option<Rc<Choice>>> = const { RefCell::new(None) };
    static LOOPING: Cell<bool> = const { Cell::new(false) };
    static PULSING: Cell<bool> = const { Cell::new(false) };
    /// The next look at the stage is planned for this time.
    static ALARM: Cell<f64> = const { Cell::new(f64::INFINITY) };
    /// The step under way was already tried again on a new device.
    static RETRIED: Cell<bool> = const { Cell::new(false) };
    /// Clocks that no submission uses now.
    static CLOCKS: RefCell<Vec<Clock>> = const { RefCell::new(Vec::new()) };
    static METER: Cell<Meter> = Cell::default();
    /// The GPU answers being waited for, and until when.
    static WAITING: RefCell<Vec<(f64, Weak<Mutex<Reply>>)>> = const { RefCell::new(Vec::new()) };
    /// The reader waits for a performance report.
    static REPORT: Cell<bool> = const { Cell::new(false) };
    /// The step under way uses a pipeline for the first time.
    static FIRST_USE: Cell<bool> = const { Cell::new(false) };
}

/// Milliseconds on a clock that page and worker share.
pub(super) fn wall() -> f64 {
    crate::web::wall()
}

fn port() -> DedicatedWorkerGlobalScope {
    js_sys::global().unchecked_into()
}
pub(super) fn tell(message: &FromWorker, parts: &[JsValue]) {
    let (body, moved) = packet(message, parts);
    let _ = port().post_message_with_transfer(&body, &moved);
}
fn answer(id: Id, outcome: Outcome, parts: &[JsValue]) {
    tell(&FromWorker::Done { id, outcome }, parts);
}

/// Entry point, called by `render.js` with every message from the page.
#[wasm_bindgen]
pub fn render_message(data: JsValue) {
    let Some((message, mut parts)) = unpack::<ToWorker>(&data) else { return };
    match message {
        ToWorker::Canvas { edges, cpu } => {
            if cpu {
                gpu::without();
            }
            gpu::set_edges(edges);
            stage::open(parts.into_iter().filter_map(|c| c.dyn_into().ok()));
        }
        ToWorker::Shader { key, source } => march::add(key, source),
        ToWorker::Guide { key, scene, script } => guides::add(key, scene, &script),
        ToWorker::Show(mut show) => {
            if let Scene::Body(job) = &mut show.scene {
                let Some(choice) = CHOICE.with_borrow(|c| c.clone().filter(|c| *c == job.choice)) else {
                    return web_sys::console::error_1(&"A view of the atlas came before its choice.".into());
                };
                job.choice = choice;
            }
            stage::show(*show);
            sign_of_life();
        }
        ToWorker::Choice(choice) => CHOICE.set(Some(whole(choice, &mut parts))),
        ToWorker::Hide => stage::hide(),
        ToWorker::Job { id, slot, work } => {
            QUEUE.with_borrow_mut(|q| q.push(id, slot, Some(work)));
        }
        ToWorker::Cancel { before } => QUEUE.with_borrow_mut(|q| q.cancel(before)),
        ToWorker::Packs { mask, home, handheld } => gpu::want(mask, home, handheld),
        ToWorker::Report => REPORT.set(true),
        ToWorker::RetryPacks => {
            gpu::retry_local();
            stage::retry();
        }
    }
    run();
}
/// A choice with the colours that came beside it.
fn whole(Whole(choice): Whole, parts: &mut Parts) -> Rc<Choice> {
    let colors = parts.pop_front().map(|p| Uint32Array::new(&p).to_vec()).unwrap_or_default();
    Rc::new(Choice { colors, ..Rc::unwrap_or_clone(choice) })
}
/// Answers the page now and then, so that it knows a dead worker from a busy one.
fn sign_of_life() {
    thread_local! { static LAST: Cell<f64> = const { Cell::new(0.) }; }
    if wall() - LAST.get() > 500. {
        LAST.set(wall());
        tell(&FromWorker::Alive, &[]);
    }
}

/// A device, a pipeline or a mesh pack arrived: waiting work may go on.
pub(super) fn wake() {
    QUEUE.with_borrow_mut(Queue::wake);
    run();
}
/// Looks again after `ms`, for things that do not report when they are ready.
pub(super) fn wake_in(ms: f64) {
    let at = wall() + ms;
    if at >= ALARM.get() - 1. {
        return;
    }
    ALARM.set(at);
    spawn_local(async move {
        crate::web::sleep(ms.ceil() as i32).await;
        if ALARM.get() == at {
            ALARM.set(f64::INFINITY);
            wake();
        }
    });
}
/// A running step notices the loss itself; otherwise start over at once.
pub(super) fn device_lost() {
    if idle() {
        forget_device();
    }
    wake();
}
/// A picture was finished: the next failure is a new one.
pub(super) fn worked() {
    RETRIED.set(false);
}
/// No step is running, so GPU objects may be replaced.
pub(super) fn idle() -> bool {
    !LOOPING.get()
}

pub(super) fn run() {
    pulse();
    if LOOPING.replace(true) {
        // The loop may wait for the GPU for long. What is made ready for the next view does not wait
        // with it: each of its steps is short, and says itself when it wants the next.
        beside();
        return;
    }
    spawn_local(async {
        loop {
            for id in QUEUE.with_borrow_mut(Queue::dropped) {
                answer(id, Outcome::Dropped, &[]);
            }
            if gpu::lost() {
                forget_device();
            }
            if REPORT.take() {
                let mut facts = live::facts().await;
                gpu::describe(&mut facts);
                tell(&FromWorker::Report(Box::new(facts)), &[]);
            }
            match cpu::step().await {
                Ok(Did::Worked(_)) => continue,
                Ok(Did::Later(ms)) => wake_in(ms),
                Ok(Did::Wait(_) | Did::Nothing) => {}
                Err((id, message)) => tell(&FromWorker::Failed { id, message, fatal: false }, &[]),
            }
            match live::step().await {
                Ok(Did::Worked(phase)) => {
                    progress(phase);
                    // A guide that plays on a slow device never leaves the loop.
                    if phase == Phase::Drawing(1.) && let Ok(Some((dev, queue))) = gpu::device() {
                        guides::ahead(&dev, &queue);
                    }
                    continue;
                }
                Ok(Did::Wait(phase)) => progress(phase),
                Ok(Did::Later(ms)) => wake_in(ms),
                Ok(Did::Nothing) => {}
                Err((_, Fault::Device(message))) if !RETRIED.replace(true) => {
                    web_sys::console::warn_1(&format!("Renderer: {message}. Trying once more on a new device.").into());
                    forget_device();
                    continue;
                }
                Err((id, fault)) => {
                    live::block(id);
                    let (message, fatal) = match fault {
                        Fault::Device(m) => (m, true),
                        Fault::View(m) => (m, false),
                    };
                    tell(&FromWorker::Failed { id, message, fatal }, &[]);
                }
            }
            if beside() {
                continue;
            }
            if let Ok(Some((dev, queue))) = gpu::device() && let Some(ms) = guides::ahead(&dev, &queue) {
                wake_in(ms);
            }
            break;
        }
        LOOPING.set(false);
    });
}

/// One step of the work beside the stage. Returns whether there was any.
fn beside() -> bool {
    let next = QUEUE.with_borrow_mut(|q| q.next().and_then(|e| Some((e.id, e.work.take()?))));
    let Some((id, work)) = next else { return false };
    let result = match &work {
        Work::Warm { key, from, step, handheld } => warm(*key, *from, *step, *handheld),
    };
    let done = match result {
        Ok(Some(done)) => done,
        Ok(None) => {
            QUEUE.with_borrow_mut(|q| q.put_back(id, work));
            return true;
        }
        // The stage reports what is wrong with the device; a scene is then compiled when it is opened.
        Err(Fault::Device(message) | Fault::View(message)) => (Outcome::Failed(message), vec![]),
    };
    if QUEUE.with_borrow_mut(|q| q.remove(id)).is_some() {
        answer(id, done.0, &done.1);
    }
    true
}
type Result3 = Result<Option<(Outcome, Vec<JsValue>)>, Fault>;
fn warm(key: u32, from: Option<usize>, step: usize, handheld: bool) -> Result3 {
    if cpu::on() {
        return Ok(Some((Outcome::Warm, vec![])));
    }
    let Some((dev, queue)) = gpu::device()? else { return Ok(None) };
    let ready = if guides::knows(key) {
        let did = guides::ready(&dev, &queue, key, from, step, handheld, live::level(), live::guide())?;
        if let Some(Did::Wait(phase)) = did {
            warming(phase);
        }
        did.is_none()
    } else {
        march::pipeline(&dev, key)?.is_some()
    };
    Ok(ready.then(|| (Outcome::Warm, vec![])))
}
thread_local! { static PART: Cell<Option<Part>> = const { Cell::new(None) }; }
/// How far the step is that the stage is about to report.
pub(super) fn part(part: Part) {
    PART.set(Some(part));
}
/// Tells the page about a view that is made ready beside the one on the stage.
fn warming(phase: Phase) {
    thread_local! { static LAST: Cell<f64> = const { Cell::new(0.) }; }
    let part = PART.take();
    if wall() - LAST.get() > 60. {
        LAST.set(wall());
        tell(&FromWorker::Warming { phase, part }, &[]);
    }
}
/// Called by `render.js` when a pipeline is asked for or finished: so many of so many.
#[wasm_bindgen]
pub fn render_pipelines(done: u32, of: u32) {
    // The renderer of the guides counts its own, together with the rest of its preparations. It compiles
    // them one by one beside another view too, and then they say nothing about that view.
    if !live::is_guide() && !guides::compiling() {
        part(Part::Shaders(done, of));
        progress(Phase::Preparing);
    }
}
/// Tells the page about a view that has no picture yet.
fn progress(phase: Phase) {
    let part = PART.take();
    if let Some(id) = live::waits() {
        tell_progress(id, phase, part);
    }
}
/// At most every 60 ms for each kind of work.
pub(super) fn tell_progress(id: Id, phase: Phase, part: Option<Part>) {
    thread_local! { static LAST: Cell<(Id, u8, f64)> = const { Cell::new((0, 0, 0.)) }; }
    let kind = match phase {
        Phase::Preparing => match part {
            None => 0,
            Some(Part::Download(..)) => 1,
            Some(Part::Upload(_)) => 3,
            Some(Part::Shaders(..)) => 4,
        },
        Phase::Loading(_) => 1,
        Phase::Drawing(_) => 2,
    };
    let (last, was, at) = LAST.get();
    if last != id || was != kind || wall() - at > 60. {
        LAST.set((id, kind, wall()));
        tell(&FromWorker::Working { id, phase, part }, &[]);
    }
}

/// While there is work, say so now and then: a long compile is not a dead worker. Also once after
/// the work, so that every request is answered, even one that changes nothing.
fn pulse() {
    if PULSING.replace(true) {
        return;
    }
    spawn_local(async {
        loop {
            crate::web::sleep(PULSE_MS).await;
            expire();
            tell(&FromWorker::Alive, &[]);
            if QUEUE.with_borrow(Queue::is_empty) && live::waits().is_none() && idle() {
                break;
            }
        }
        PULSING.set(false);
    });
}

/// Everything made by the lost device goes. The next step asks for a new one.
fn forget_device() {
    gpu::forget_device();
    guides::forget_device();
    march::forget_device();
    live::forget_device();
    CLOCKS.take();
    METER.take();
}

/* ------------------------------ waiting and timing ----------------------------- */

/// GPU timestamps, where the device has them. They leave out compiling and queueing. One clock
/// belongs to one submission.
pub(super) struct Clock {
    set: QuerySet,
    resolved: Buffer,
    read: Buffer,
}
impl Clock {
    pub(super) fn get(dev: &Device) -> Option<Self> {
        if !dev.features().contains(Features::TIMESTAMP_QUERY) {
            return None;
        }
        Some(CLOCKS.with_borrow_mut(Vec::pop).unwrap_or_else(|| {
            let buffer = |usage| dev.create_buffer(&BufferDescriptor { label: Some("Clock"), size: 16, usage, mapped_at_creation: false });
            Self {
                set: dev.create_query_set(&QuerySetDescriptor { label: Some("Clock"), ty: QueryType::Timestamp, count: 2 }),
                resolved: buffer(BufferUsages::QUERY_RESOLVE | BufferUsages::COPY_SRC),
                read: buffer(BufferUsages::COPY_DST | BufferUsages::MAP_READ),
            }
        }))
    }
    /// What pass `i` of the `count` in a submission notes.
    pub(super) fn writes(&self, i: usize, count: usize) -> Option<RenderPassTimestampWrites<'_>> {
        super::tiles::stamps(i, count).map(|[first, last]| RenderPassTimestampWrites {
            query_set: &self.set,
            beginning_of_pass_write_index: first.then_some(0),
            end_of_pass_write_index: last.then_some(1),
        })
    }
}

/// Submissions of one picture on their way, each with what it was about.
pub(super) struct Flight<T> {
    sent: VecDeque<(Sent, T)>,
}
struct Sent {
    at: f64,
    clock: Option<Clock>,
    reply: Arc<Mutex<Reply>>,
}
impl<T> Default for Flight<T> {
    fn default() -> Self {
        Self { sent: VecDeque::new() }
    }
}
impl<T> Flight<T> {
    pub(super) fn is_empty(&self) -> bool {
        self.sent.is_empty()
    }
    /// Another submission may follow. The first use of a pipeline goes alone: it can take long.
    pub(super) fn has_room(&self) -> bool {
        self.sent.len() < if FIRST_USE.get() { 1 } else { IN_FLIGHT }
    }
    /// Submits. `clock`: the one that its passes note their times in.
    pub(super) fn send(&mut self, queue: &wgpu::Queue, mut enc: CommandEncoder, clock: Option<Clock>, about: T) {
        if let Some(clock) = &clock {
            enc.resolve_query_set(&clock.set, 0..2, &clock.resolved, 0);
            enc.copy_buffer_to_buffer(&clock.resolved, 0, &clock.read, 0, 16);
        }
        let at = wall();
        queue.submit([enc.finish()]);
        self.push(queue, at, clock, about);
    }
    /// Notes something that was submitted at `at`, just now.
    pub(super) fn sent(&mut self, queue: &wgpu::Queue, at: f64, about: T) {
        self.push(queue, at, None, about);
    }
    fn push(&mut self, queue: &wgpu::Queue, at: f64, clock: Option<Clock>, about: T) {
        let reply = ask(|done| match &clock {
            Some(clock) => clock.read.map_async(MapMode::Read, .., move |r| done(r.is_ok())),
            None => queue.on_submitted_work_done(move || done(true)),
        });
        self.sent.push_back((Sent { at, clock, reply }, about));
    }
    /// Waits for the oldest one. Returns its GPU time in ms.
    pub(super) async fn land(&mut self) -> Result<Option<(f32, T)>, Fault> {
        let Some((sent, about)) = self.sent.pop_front() else { return Ok(None) };
        let ended = answer_to(&sent.reply).await?;
        let noted = match sent.clock {
            Some(clock) => {
                let bytes = taken(&clock.read)?;
                let at = |i: usize| u64::from_le_bytes(bytes[i * 8..i * 8 + 8].try_into().unwrap());
                CLOCKS.with_borrow_mut(|c| c.push(clock));
                Some(at(1).saturating_sub(at(0)) as f32 / 1e6)
            }
            None => None,
        };
        let mut meter = METER.get();
        let ms = meter.read(noted, sent.at, ended);
        METER.set(meter);
        note(ms);
        Ok(Some((ms, about)))
    }
}
/// Waits until the GPU has done everything submitted so far. Returns the time since `started`.
pub(super) async fn settle(queue: &wgpu::Queue, started: f64) -> Result<f32, Fault> {
    let mut flight = Flight::default();
    flight.sent(queue, started, ());
    flight.land().await.map(|landed| landed.map_or(0., |l| l.0))
}
/// Two tests for the performance report: ms of an empty submission, and GB/s of a texture copy.
pub(super) async fn basics(dev: &Device, queue: &wgpu::Queue) -> Result<(f32, f32), Fault> {
    let mut times = vec![];
    for _ in 0..20 {
        let enc = dev.create_command_encoder(&Default::default());
        let started = wall();
        queue.submit([enc.finish()]);
        times.push(settle(queue, started).await?);
    }
    times.sort_by(f32::total_cmp);
    const SIDE: u32 = 2048;
    const COPIES: u32 = 8;
    let make = || texture(dev, TextureFormat::Rgba16Float, [SIDE; 2], TextureUsages::COPY_SRC | TextureUsages::COPY_DST);
    let (a, b) = (make(), make());
    let mut best = f32::MAX;
    for _ in 0..4 {
        let mut enc = dev.create_command_encoder(&Default::default());
        for i in 0..COPIES {
            let (from, to) = if i % 2 == 0 { (&a, &b) } else { (&b, &a) };
            enc.copy_texture_to_texture(from.as_image_copy(), to.as_image_copy(), extent([SIDE; 2]));
        }
        let started = wall();
        queue.submit([enc.finish()]);
        best = best.min(settle(queue, started).await?);
    }
    a.destroy();
    b.destroy();
    // Each byte is read and written.
    let bytes = 2. * 8. * (SIDE * SIDE) as f32 * COPIES as f32;
    Ok((times[times.len() / 2], bytes / best.max(0.01) * 1e-6))
}
/// The longest submission so far, for diagnostics.
fn note(ms: f32) {
    thread_local! { static LONGEST: Cell<f32> = const { Cell::new(0.) }; }
    if ms > LONGEST.get() {
        LONGEST.set(ms);
        crate::perf::mark("longest-slice", f64::from(ms));
    }
}

/// One answer from the GPU. wgpu's callbacks must be `Send`, so it is shared by a lock.
#[derive(Default)]
struct Reply {
    /// Whether it worked, and when it came.
    ok: Option<(bool, f64)>,
    waker: Option<Waker>,
}
impl Reply {
    fn give(reply: &Mutex<Self>, ok: bool) {
        if let Ok(mut r) = reply.lock() {
            r.ok.get_or_insert((ok, wall()));
            if let Some(waker) = r.waker.take() {
                waker.wake();
            }
        }
    }
}

/// Runs `start` with a callback. [`pulse`] ends a wait that takes too long.
fn ask(start: impl FnOnce(Box<dyn FnOnce(bool) + Send>)) -> Arc<Mutex<Reply>> {
    let reply = Arc::new(Mutex::new(Reply::default()));
    let given = reply.clone();
    start(Box::new(move |ok| Reply::give(&given, ok)));
    WAITING.with_borrow_mut(|w| {
        w.retain(|(_, r)| r.strong_count() > 0);
        w.push((wall() + patience(FIRST_USE.get(), gpu::software()), Arc::downgrade(&reply)));
    });
    reply
}
/// Waits for the callback. Returns when it came.
async fn answer_to(reply: &Mutex<Reply>) -> Result<f64, Fault> {
    let (ok, at) = std::future::poll_fn(|cx| {
        let Ok(mut r) = reply.lock() else { return Poll::Ready((false, 0.)) };
        match r.ok {
            Some(ok) => Poll::Ready(ok),
            None => {
                r.waker = Some(cx.waker().clone());
                Poll::Pending
            }
        }
    })
    .await;
    if ok { Ok(at) } else { Err(Fault::Device("the GPU did not answer".into())) }
}
/// Tells how long to wait for the steps that follow.
pub(super) fn first_use(yes: bool) {
    FIRST_USE.set(yes);
}
/// Gives up on answers that are overdue.
fn expire() {
    let late: Vec<_> = WAITING.with_borrow(|w| w.iter().filter(|(until, _)| wall() > *until).filter_map(|(_, r)| r.upgrade()).collect());
    late.iter().for_each(|reply| Reply::give(reply, false));
}

async fn mapped(buffer: &Buffer) -> Result<Vec<u8>, Fault> {
    answer_to(&ask(|done| buffer.map_async(MapMode::Read, .., move |r| done(r.is_ok())))).await?;
    taken(buffer)
}
/// The bytes of a mapped buffer, which is then free again.
fn taken(buffer: &Buffer) -> Result<Vec<u8>, Fault> {
    let bytes = buffer
        .get_mapped_range(..)
        .map(|b| b.to_vec())
        .map_err(|_| Fault::Device("the GPU returned no data".into()));
    buffer.unmap();
    bytes
}

/// A small texture on its way to the CPU.
pub(super) struct Readback {
    buffer: Buffer,
    pub size: [u32; 2],
    texel: u32,
    row: u32,
}
impl Readback {
    pub(super) fn new(dev: &Device, enc: &mut CommandEncoder, texture: &Texture, size: [u32; 2], texel: u32) -> Self {
        let row = (size[0] * texel).next_multiple_of(256);
        let buffer = dev.create_buffer(&BufferDescriptor {
            label: Some("Readback"),
            size: u64::from(row) * u64::from(size[1]),
            usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        enc.copy_texture_to_buffer(
            texture.as_image_copy(),
            TexelCopyBufferInfo {
                buffer: &buffer,
                layout: TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: None },
            },
            extent(size),
        );
        Self { buffer, size, texel, row }
    }
    /// The rows without their padding.
    pub(super) async fn bytes(self) -> Result<Vec<u8>, Fault> {
        let bytes = mapped(&self.buffer).await?;
        self.buffer.destroy();
        let tight = (self.size[0] * self.texel) as usize;
        let mut out = Vec::with_capacity(tight * self.size[1] as usize);
        for line in bytes.chunks_exact(self.row as usize) {
            out.extend_from_slice(&line[..tight]);
        }
        Ok(out)
    }
}

/* -------------------------------- small GPU parts ------------------------------- */

pub(super) fn extent([width, height]: [u32; 2]) -> Extent3d {
    Extent3d { width, height, depth_or_array_layers: 1 }
}
pub(super) fn texture(dev: &Device, format: TextureFormat, size: [u32; 2], usage: TextureUsages) -> Texture {
    dev.create_texture(&TextureDescriptor {
        label: None,
        size: extent(size),
        mip_level_count: 1,
        sample_count: 1,
        dimension: TextureDimension::D2,
        format,
        usage,
        view_formats: &[],
    })
}
/// Compiles beside other work, without blocking the browser's GPU process.
pub(super) fn compile(dev: &Device, desc: &RenderPipelineDescriptor) -> impl Future<Output = Result<RenderPipeline, String>> + use<> {
    let pending = dev.create_render_pipeline_async(desc);
    async move {
        match pending {
            Some(pipeline) => within(pipeline, patience_to_compile(gpu::software())).await.unwrap_or_else(|| Err("the browser did not finish a shader".into())),
            None => Err("this device is not on WebGPU".into()),
        }
    }
}
/// What comes of `work` within `ms`, or `None`.
async fn within<T>(work: impl Future<Output = T>, ms: f64) -> Option<T> {
    if !ms.is_finite() {
        return Some(work.await);
    }
    let (mut work, mut late) = (std::pin::pin!(work), std::pin::pin!(crate::web::sleep(ms as i32)));
    std::future::poll_fn(|cx| match work.as_mut().poll(cx) {
        Poll::Ready(done) => Poll::Ready(Some(done)),
        Poll::Pending => late.as_mut().poll(cx).map(|()| None),
    })
    .await
}
/// A full-screen pass of `look.wgsl`.
/// `edges`: the depths it reads have several samples for a pixel.
pub(super) fn sampled_pass(dev: &Device, entry: &'static str, format: TextureFormat, edges: bool) -> impl Future<Output = Result<RenderPipeline, String>> + use<> {
    let text = super::atlas_shader::variant(include_str!("look.wgsl"), edges);
    let module = dev.create_shader_module(ShaderModuleDescriptor { label: Some("look"), source: ShaderSource::Wgsl(text.into()) });
    compile(dev, &RenderPipelineDescriptor {
        label: Some(entry),
        layout: None,
        cache: None,
        multiview_mask: None,
        vertex: VertexState { module: &module, entry_point: Some("screen"), compilation_options: Default::default(), buffers: &[] },
        primitive: Default::default(),
        multisample: Default::default(),
        depth_stencil: None,
        fragment: Some(FragmentState {
            module: &module,
            entry_point: Some(entry),
            compilation_options: Default::default(),
            targets: &[Some(format.into())],
        }),
    })
}
/// Fills `out` with one triangle.
pub(super) fn whole_pass(enc: &mut CommandEncoder, out: &TextureView, pipe: &RenderPipeline, bind: &BindGroup, timing: Option<RenderPassTimestampWrites>) {
    let mut pass = enc.begin_render_pass(&RenderPassDescriptor {
        timestamp_writes: timing,
        color_attachments: &[Some(RenderPassColorAttachment {
            view: out,
            depth_slice: None,
            resolve_target: None,
            ops: Operations { load: LoadOp::Clear(Color::TRANSPARENT), store: StoreOp::Store },
        })],
        ..Default::default()
    });
    pass.set_pipeline(pipe);
    pass.set_bind_group(0, bind, &[]);
    pass.draw(0..3, 0..1);
}
