//! Render pipelines, compiled when first asked for. In the browser every pipeline uses the
//! asynchronous constructor, a few at a time: compiling runs in the process that also draws the page,
//! and a hundred at once stop the page for as long as they take. Natively one is built per call.
use super::shaders::{self, Counts};
use crate::format::VERTEX_BYTES;
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque, hash_map::Entry};
use std::rc::Rc;
use wgpu::*;

/// One instance for `motes.wgsl`.
pub const MOTE_BYTES: u64 = 48;
pub const HDR: TextureFormat = TextureFormat::Rgba16Float;
pub const DEPTH: TextureFormat = TextureFormat::Depth32Float;
pub const NORMAL: TextureFormat = TextureFormat::Rgb10a2Unorm;
pub const CONTACT: TextureFormat = TextureFormat::R8Unorm;
pub const IDS: TextureFormat = TextureFormat::Rg32Uint;
pub const OUTPUT: TextureFormat = TextureFormat::Rgba8Unorm;
pub const DISTANCE: TextureFormat = TextureFormat::R32Float;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Post {
    Occlusion,
    OcclusionBlur,
    SoftenX,
    SoftenY,
    ShrinkFirst,
    Shrink,
    Grow,
    Gather,
    Present,
    PresentGathered,
    Distances,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Studio {
    Draw,
    Halve,
    Blur,
    Receive,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Key {
    /// `holes`: the part has an open cut or, for the shadow, is fading.
    Shadow { holes: bool },
    Normals { holes: bool },
    /// `colors`: colour attachments of the pass it runs in; none of them is written.
    Depth { cut: bool, samples: u32, colors: u32 },
    /// Empties the depth of a rectangle, and the normals (`colors`) with it.
    Wipe { samples: u32, colors: bool },
    Ids,
    Surface { kind: u32, cut: bool, ghost: bool, samples: u32, counts: Counts },
    Backdrop { samples: u32, soft: bool },
    /// Chips and droplets in the air.
    Motes { samples: u32, soft: bool },
    Post(Post, Counts),
    Studio(Studio),
    Copy(TextureFormat),
    Warp(TextureFormat),
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Module {
    Depth,
    Studio,
    Warp,
    Motes,
    Post(Counts),
    Surface(u32, Counts),
}
enum Slot {
    Waiting,
    Ready(RenderPipeline),
    /// Natively a broken shader stops the program instead.
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    Failed(String),
}

pub struct Layouts {
    pub scene: BindGroupLayout,
    pub lit: BindGroupLayout,
    pub post: BindGroupLayout,
    pub studio: BindGroupLayout,
    pub empty: BindGroupLayout,
    pub warp: BindGroupLayout,
    depth_pipe: PipelineLayout,
    lit_pipe: PipelineLayout,
    post_pipe: PipelineLayout,
    studio_pipe: PipelineLayout,
    copy_pipe: PipelineLayout,
    warp_pipe: PipelineLayout,
}

/// Pipelines that the browser compiles at a time, when a picture waits for them. Only one of those that
/// may be needed later, and only one where compiling has been seen to take longer than [`SLOW`].
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
const AT_ONCE: usize = 2;
/// ms.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
const SLOW: f64 = 100.;
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
fn at_once(longest: Option<f64>) -> usize {
    match longest {
        Some(ms) if ms <= SLOW => AT_ONCE,
        // The first one tells how fast this browser is.
        _ => 1,
    }
}

/// Pipelines that are asked for and not begun: those a picture waits for go first.
#[derive(Default)]
struct Line {
    now: VecDeque<Key>,
    later: VecDeque<Key>,
}
impl Line {
    /// `busy`: how many are being compiled, of at most `most`.
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    fn next(&mut self, busy: usize, most: usize) -> Option<Key> {
        if busy < most && let Some(key) = self.now.pop_front() {
            return Some(key);
        }
        if busy == 0 { self.later.pop_front() } else { None }
    }
    /// A picture waits for this one now.
    fn hurry(&mut self, key: Key) {
        if let Some(i) = self.later.iter().position(|k| *k == key) {
            self.later.remove(i);
            self.now.push_back(key);
        }
    }
}

pub struct Pipelines {
    pub layouts: Layouts,
    modules: RefCell<HashMap<Module, ShaderModule>>,
    slots: Rc<RefCell<HashMap<Key, Slot>>>,
    /// Being compiled by the browser.
    busy: Rc<Cell<usize>>,
    line: RefCell<Line>,
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    /// The longest time one took, in ms, and the clock for that.
    longest: Rc<Cell<Option<f64>>>,
    pub clock: Cell<fn() -> f64>,
    /// Since when nothing has been finished, and how long that may last.
    since: Rc<Cell<f64>>,
    pub patience: Cell<f64>,
}

fn entry(binding: u32, visibility: ShaderStages, ty: BindingType) -> BindGroupLayoutEntry {
    BindGroupLayoutEntry { binding, visibility, ty, count: None }
}
fn texture(sample_type: TextureSampleType, view_dimension: TextureViewDimension) -> BindingType {
    BindingType::Texture { sample_type, view_dimension, multisampled: false }
}
const FLOAT: TextureSampleType = TextureSampleType::Float { filterable: true };

impl Layouts {
    fn new(dev: &Device) -> Self {
        let group = |label, entries: &[BindGroupLayoutEntry]| {
            dev.create_bind_group_layout(&BindGroupLayoutDescriptor { label: Some(label), entries })
        };
        let buffer = |ty, dynamic| BindingType::Buffer { ty, has_dynamic_offset: dynamic, min_binding_size: None };
        let uniform = buffer(BufferBindingType::Uniform, false);
        let storage = buffer(BufferBindingType::Storage { read_only: true }, false);
        let (both, fs) = (ShaderStages::VERTEX_FRAGMENT, ShaderStages::FRAGMENT);
        let scene = group(
            "scene",
            &[
                entry(0, both, uniform),
                entry(1, both, uniform),
                entry(2, both, storage),
                entry(3, fs, storage),
                entry(4, both, uniform),
            ],
        );
        let linear = BindingType::Sampler(SamplerBindingType::Filtering);
        let volume = texture(FLOAT, TextureViewDimension::D3);
        let cube = texture(FLOAT, TextureViewDimension::Cube);
        let flat = texture(FLOAT, TextureViewDimension::D2);
        let depth = texture(TextureSampleType::Depth, TextureViewDimension::D2);
        let lit = group(
            "lit",
            &[
                entry(0, fs, volume),
                entry(1, fs, volume),
                entry(2, fs, volume),
                entry(3, fs, linear),
                entry(4, fs, cube),
                entry(5, fs, cube),
                entry(6, fs, linear),
                entry(7, fs, depth),
                entry(8, fs, BindingType::Sampler(SamplerBindingType::Comparison)),
                entry(9, fs, flat),
                entry(10, fs, depth),
            ],
        );
        let post = group(
            "post",
            &[
                entry(0, fs, flat),
                entry(1, fs, flat),
                entry(2, fs, flat),
                entry(3, fs, flat),
                entry(4, fs, depth),
                entry(5, fs, linear),
            ],
        );
        let studio = group(
            "studio",
            &[entry(0, fs, buffer(BufferBindingType::Uniform, true)), entry(1, fs, cube), entry(2, fs, linear)],
        );
        let empty = group("empty", &[]);
        let exact = texture(TextureSampleType::Float { filterable: false }, TextureViewDimension::D2);
        let warp = group("warp", &[entry(0, fs, uniform), entry(1, fs, flat), entry(2, fs, exact), entry(3, fs, linear)]);
        let pipe = |label, groups: &[Option<&BindGroupLayout>]| {
            dev.create_pipeline_layout(&PipelineLayoutDescriptor {
                label: Some(label),
                bind_group_layouts: groups,
                immediate_size: 0,
            })
        };
        Layouts {
            depth_pipe: pipe("depth", &[Some(&scene)]),
            lit_pipe: pipe("lit", &[Some(&scene), Some(&lit)]),
            post_pipe: pipe("post", &[Some(&scene), Some(&post)]),
            studio_pipe: pipe("studio", &[Some(&studio)]),
            copy_pipe: pipe("copy", &[Some(&empty), Some(&post)]),
            warp_pipe: pipe("warp", &[Some(&warp)]),
            warp,
            scene,
            lit,
            post,
            studio,
            empty,
        }
    }
}

impl Pipelines {
    pub fn new(dev: &Device) -> Self {
        Pipelines {
            layouts: Layouts::new(dev),
            modules: Default::default(),
            slots: Default::default(),
            busy: Default::default(),
            line: Default::default(),
            longest: Default::default(),
            clock: Cell::new(|| 0.),
            since: Default::default(),
            patience: Cell::new(f64::INFINITY),
        }
    }
    fn module(&self, dev: &Device, which: Module) -> ShaderModule {
        let build = || {
            let source = match which {
                Module::Depth => shaders::depth(),
                Module::Studio => shaders::studio(),
                Module::Warp => shaders::warp(),
                Module::Motes => shaders::motes(),
                Module::Post(c) => shaders::post(c),
                Module::Surface(kind, c) => shaders::surface(kind as usize, c),
            };
            dev.create_shader_module(ShaderModuleDescriptor { label: None, source: ShaderSource::Wgsl(source.into()) })
        };
        self.modules.borrow_mut().entry(which).or_insert_with(build).clone()
    }
    /// Starts compiling every pipeline in `keys` that is not there yet. True when all are ready.
    pub fn want(&self, dev: &Device, keys: &[Key]) -> bool {
        let mut ready = true;
        for &key in keys {
            match self.slots.borrow_mut().entry(key) {
                Entry::Occupied(slot) if matches!(slot.get(), Slot::Ready(_)) => continue,
                Entry::Occupied(_) => self.line.borrow_mut().hurry(key),
                Entry::Vacant(slot) => {
                    slot.insert(Slot::Waiting);
                    self.line.borrow_mut().now.push_back(key);
                }
            }
            ready = false;
        }
        self.start(dev);
        ready
    }
    /// The pipelines that may be needed later, in this order, instead of those expected before. They are
    /// compiled one by one, when no picture waits for any. Goes on with [`Pipelines::poll`].
    pub fn expect(&self, keys: &[Key]) {
        let mut slots = self.slots.borrow_mut();
        let mut line = self.line.borrow_mut();
        for key in line.later.drain(..) {
            slots.remove(&key);
        }
        for &key in keys {
            if let Entry::Vacant(slot) = slots.entry(key) {
                slot.insert(Slot::Waiting);
                line.later.push_back(key);
            }
        }
    }
    /// How many of these are not ready.
    pub fn missing(&self, keys: &[Key]) -> usize {
        let slots = self.slots.borrow();
        keys.iter().filter(|k| !matches!(slots.get(k), Some(Slot::Ready(_)))).count()
    }
    pub fn get(&self, key: Key) -> Option<RenderPipeline> {
        match self.slots.borrow().get(&key) {
            Some(Slot::Ready(p)) => Some(p.clone()),
            _ => None,
        }
    }
    pub fn compiling(&self) -> bool {
        self.busy.get() > 0
    }
    /// Pipelines asked for and not ready, whether something waits for them or not.
    pub fn waiting(&self) -> usize {
        let line = self.line.borrow();
        line.now.len() + line.later.len() + self.busy.get()
    }
    /// The first compile error, if any.
    pub fn error(&self) -> Option<String> {
        if self.compiling() && self.clock.get()() - self.since.get() > self.patience.get() {
            return Some("the browser did not finish it".into());
        }
        self.slots.borrow().iter().find_map(|(k, s)| match s {
            Slot::Failed(e) => Some(format!("{k:?}: {e}")),
            _ => None,
        })
    }
    /// Natively this builds one pipeline. In the browser it begins the next ones.
    pub fn poll(&self, dev: &Device) {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let mut line = self.line.borrow_mut();
            let next = line.now.pop_front().or_else(|| line.later.pop_front());
            drop(line);
            if let Some(key) = next {
                let pipeline = self.describe(dev, key, |desc| dev.create_render_pipeline(desc));
                self.slots.borrow_mut().insert(key, Slot::Ready(pipeline));
            }
        }
        self.start(dev);
    }
    #[cfg(not(target_arch = "wasm32"))]
    fn start(&self, _: &Device) {}
    #[cfg(target_arch = "wasm32")]
    fn start(&self, dev: &Device) {
        loop {
            let Some(key) = self.line.borrow_mut().next(self.busy.get(), at_once(self.longest.get())) else { return };
            let Some(future) = self.describe(dev, key, |desc| dev.create_render_pipeline_async(desc)) else {
                // The other constructor would stop the whole page.
                self.slots.borrow_mut().insert(key, Slot::Failed("this device is not on WebGPU".into()));
                continue;
            };
            let (slots, busy) = (self.slots.clone(), self.busy.clone());
            if busy.get() == 0 {
                self.since.set(self.clock.get()());
            }
            busy.set(busy.get() + 1);
            let since = self.since.clone();
            let (longest, clock) = (self.longest.clone(), self.clock.get());
            let begun = clock();
            wasm_bindgen_futures::spawn_local(async move {
                let slot = match future.await {
                    Ok(pipeline) => Slot::Ready(pipeline),
                    Err(error) => Slot::Failed(error),
                };
                longest.set(Some(longest.get().unwrap_or(0.).max(clock() - begun)));
                slots.borrow_mut().insert(key, slot);
                since.set(clock());
                busy.set(busy.get() - 1);
            });
        }
    }

    fn describe<T>(&self, dev: &Device, key: Key, make: impl FnOnce(&RenderPipelineDescriptor) -> T) -> T {
        let attributes = vertex_attr_array![
            0 => Unorm16x4, 1 => Snorm16x2, 2 => Snorm16x2, 3 => Uint8x4, 4 => Unorm8x4, 5 => Unorm8x4
        ];
        let mesh = [Some(VertexBufferLayout {
            array_stride: VERTEX_BYTES as u64,
            step_mode: VertexStepMode::Vertex,
            attributes: &attributes,
        })];
        let air = vertex_attr_array![0 => Float32x4, 1 => Float32x4, 2 => Float32x4];
        let motes = [Some(VertexBufferLayout {
            array_stride: MOTE_BYTES,
            step_mode: VertexStepMode::Instance,
            attributes: &air,
        })];
        let plain = |format: TextureFormat| Some(ColorTargetState::from(format));
        let l = &self.layouts;
        struct Plan<'a> {
            module: Module,
            layout: &'a PipelineLayout,
            vertex: &'a str,
            fragment: Option<&'a str>,
            targets: Vec<Option<ColorTargetState>>,
            depth: Option<(bool, CompareFunction)>,
            bias: DepthBiasState,
            samples: u32,
            cull: Option<Face>,
            mesh: bool,
        }
        let base = Plan {
            module: Module::Depth,
            layout: &l.depth_pipe,
            vertex: "vs",
            fragment: None,
            targets: vec![],
            depth: Some((true, CompareFunction::Greater)),
            bias: Default::default(),
            samples: 1,
            cull: Some(Face::Back),
            mesh: true,
        };
        let screen = |module, layout, fragment, format| Plan {
            module,
            layout,
            vertex: "screen",
            fragment: Some(fragment),
            targets: vec![plain(format)],
            depth: None,
            cull: None,
            mesh: false,
            ..base
        };
        let cull = |cut: bool| if cut { None } else { Some(Face::Back) };
        let plan = match key {
            Key::Shadow { holes } => Plan {
                vertex: "vs_light",
                fragment: holes.then_some("holes"),
                depth: Some((true, CompareFunction::Less)),
                bias: DepthBiasState { constant: 0, slope_scale: 1.2, clamp: 0. },
                cull: cull(holes),
                ..base
            },
            Key::Normals { holes } => Plan {
                fragment: Some(if holes { "normals_holes" } else { "normals" }),
                targets: vec![plain(NORMAL)],
                cull: cull(holes),
                ..base
            },
            Key::Depth { cut, samples, colors } => {
                let unwritten = ColorTargetState { write_mask: ColorWrites::empty(), ..HDR.into() };
                let fragment = if cut { Some("cut_only") } else { (colors > 0).then_some("nothing") };
                Plan { fragment, targets: vec![Some(unwritten); colors as usize], samples, cull: cull(cut), ..base }
            }
            Key::Wipe { samples, colors } => Plan {
                vertex: "everywhere",
                fragment: colors.then_some("no_normal"),
                targets: if colors { vec![plain(NORMAL)] } else { vec![] },
                depth: Some((true, CompareFunction::Always)),
                samples,
                cull: None,
                mesh: false,
                ..base
            },
            Key::Ids => Plan { fragment: Some("ids"), targets: vec![plain(IDS)], cull: None, ..base },
            Key::Surface { kind, cut, ghost, samples, counts } => {
                let over = |src| BlendComponent {
                    src_factor: src,
                    dst_factor: BlendFactor::OneMinusSrcAlpha,
                    operation: BlendOperation::Add,
                };
                let mut color = ColorTargetState::from(HDR);
                let mut soft = ColorTargetState::from(HDR);
                if ghost {
                    // Colour arrives multiplied by its opacity, so highlights can stay bright on
                    // thin parts. The diffuse amount in alpha fades with what the ghost covers.
                    color.blend = Some(BlendState { color: over(BlendFactor::One), alpha: over(BlendFactor::Zero) });
                    soft.write_mask = ColorWrites::empty();
                }
                let mut targets = vec![Some(color)];
                if counts.scatter {
                    targets.push(Some(soft));
                }
                Plan {
                    module: Module::Surface(kind, counts),
                    layout: &l.lit_pipe,
                    fragment: Some(match (ghost, counts.scatter) {
                        (false, true) => "solid_soft",
                        (false, false) => "solid",
                        (true, true) => "ghost_soft",
                        (true, false) => "ghost",
                    }),
                    targets,
                    depth: Some((false, CompareFunction::Equal)),
                    samples,
                    cull: cull(cut),
                    ..base
                }
            }
            Key::Motes { samples, soft } => Plan {
                module: Module::Motes,
                layout: &l.lit_pipe,
                fragment: Some(if soft { "mote_soft" } else { "mote" }),
                targets: vec![plain(HDR); 1 + soft as usize],
                samples,
                cull: None,
                ..base
            },
            Key::Backdrop { samples, soft } => Plan {
                module: Module::Post(Counts::LOW),
                layout: &l.depth_pipe,
                vertex: "screen",
                fragment: Some(if soft { "backdrop_soft" } else { "backdrop" }),
                targets: vec![plain(HDR); 1 + soft as usize],
                depth: Some((false, CompareFunction::Equal)),
                samples,
                cull: None,
                mesh: false,
                ..base
            },
            Key::Post(pass, counts) => {
                let (name, format) = match pass {
                    Post::Occlusion => ("occlusion", CONTACT),
                    Post::OcclusionBlur => ("occlusion_blur", CONTACT),
                    Post::SoftenX => ("soften_x", HDR),
                    Post::SoftenY => ("soften_y", HDR),
                    Post::ShrinkFirst => ("shrink_first", HDR),
                    Post::Shrink => ("shrink", HDR),
                    Post::Grow => ("grow", HDR),
                    Post::Gather => ("gather", HDR),
                    Post::Present => ("present", OUTPUT),
                    Post::PresentGathered => ("present_gathered", OUTPUT),
                    Post::Distances => ("distances", DISTANCE),
                };
                let mut plan = screen(Module::Post(counts), &l.post_pipe, name, format);
                if pass == Post::Gather {
                    plan.targets[0].as_mut().unwrap().blend = Some(BlendState::ALPHA_BLENDING);
                }
                plan
            }
            Key::Studio(pass) => {
                let name = match pass {
                    Studio::Draw => "draw",
                    Studio::Halve => "halve",
                    Studio::Blur => "blur",
                    Studio::Receive => "receive",
                };
                screen(Module::Studio, &l.studio_pipe, name, HDR)
            }
            Key::Warp(format) => screen(Module::Warp, &l.warp_pipe, "warp", format),
            Key::Copy(format) => screen(Module::Post(Counts::LOW), &l.copy_pipe, "copy", format),
        };
        let module = self.module(dev, plan.module);
        make(&RenderPipelineDescriptor {
            label: Some(&format!("{key:?}")),
            layout: Some(plan.layout),
            vertex: VertexState {
                module: &module,
                entry_point: Some(plan.vertex),
                compilation_options: Default::default(),
                buffers: match plan.module {
                    Module::Motes => &motes,
                    _ if plan.mesh => &mesh,
                    _ => &[],
                },
            },
            primitive: PrimitiveState { cull_mode: plan.cull, ..Default::default() },
            depth_stencil: plan.depth.map(|(write, compare)| DepthStencilState {
                format: DEPTH,
                depth_write_enabled: Some(write),
                depth_compare: Some(compare),
                stencil: Default::default(),
                bias: plan.bias,
            }),
            multisample: MultisampleState { count: plan.samples, ..Default::default() },
            fragment: plan.fragment.map(|name| FragmentState {
                module: &module,
                entry_point: Some(name),
                compilation_options: Default::default(),
                targets: &plan.targets,
            }),
            multiview_mask: None,
            cache: None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hundred_pipelines_are_compiled_a_few_at_a_time() {
        let key = |kind| Key::Surface { kind, cut: false, ghost: false, samples: 4, counts: Counts::LOW };
        let mut line = Line::default();
        line.later.extend((0..100).map(key));
        // Nothing waits: one by one.
        assert_eq!(line.next(0, 2), Some(key(0)));
        assert_eq!(line.next(1, 2), None);
        // A picture waits for two of them: they go first, and never more than `AT_ONCE`.
        line.hurry(key(70));
        line.hurry(key(80));
        assert_eq!(line.next(1, 2), Some(key(70)));
        assert_eq!(line.next(2, 2), None);
        assert_eq!(line.next(1, 2), Some(key(80)));
        assert_eq!(line.next(1, 2), None);
        assert_eq!(line.next(0, 2), Some(key(1)));
        assert_eq!(line.later.len(), 96);
        // One alone until the browser is known, and wherever one takes long.
        assert_eq!([None, Some(20.), Some(101.)].map(at_once), [1, 2, 1]);
        line.hurry(key(5));
        assert_eq!(line.next(1, at_once(Some(400.))), None);
    }
}
