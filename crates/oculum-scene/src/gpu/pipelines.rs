//! Render pipelines, compiled when first asked for. In the browser every pipeline uses the
//! asynchronous constructor, so compiling never holds up a frame; natively one is built per call.
use super::shaders::{self, Counts};
use crate::format::VERTEX_BYTES;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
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

pub struct Pipelines {
    pub layouts: Layouts,
    modules: RefCell<HashMap<Module, ShaderModule>>,
    slots: Rc<RefCell<HashMap<Key, Slot>>>,
    waiting: Rc<Cell<usize>>,
    /// Asked for and not yet built. Only used where there is no asynchronous constructor.
    queue: RefCell<Vec<Key>>,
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
            waiting: Default::default(),
            queue: Default::default(),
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
            let state = match self.slots.borrow().get(&key) {
                Some(Slot::Ready(_)) => Some(true),
                Some(_) => Some(false),
                None => None,
            };
            if state.is_none() {
                self.slots.borrow_mut().insert(key, Slot::Waiting);
                self.waiting.set(self.waiting.get() + 1);
                self.start(dev, key);
            } else if state == Some(false) {
                // Something waits for it now, so it goes next.
                let mut queue = self.queue.borrow_mut();
                if let Some(i) = queue.iter().position(|k| *k == key) {
                    let key = queue.remove(i);
                    queue.push(key);
                }
            }
            ready &= state == Some(true);
        }
        ready
    }
    pub fn get(&self, key: Key) -> Option<RenderPipeline> {
        match self.slots.borrow().get(&key) {
            Some(Slot::Ready(p)) => Some(p.clone()),
            _ => None,
        }
    }
    /// Pipelines still compiling.
    pub fn waiting(&self) -> usize {
        self.waiting.get()
    }
    /// The first compile error, if any.
    pub fn error(&self) -> Option<String> {
        self.slots.borrow().iter().find_map(|(k, s)| match s {
            Slot::Failed(e) => Some(format!("{k:?}: {e}")),
            _ => None,
        })
    }
    /// Builds one queued pipeline where the platform has no asynchronous constructor.
    pub fn poll(&self, dev: &Device) {
        let next = self.queue.borrow_mut().pop();
        if let Some(key) = next {
            let pipeline = self.describe(dev, key, |desc| dev.create_render_pipeline(desc));
            self.slots.borrow_mut().insert(key, Slot::Ready(pipeline));
            self.waiting.set(self.waiting.get() - 1);
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    fn start(&self, _: &Device, key: Key) {
        self.queue.borrow_mut().insert(0, key);
    }
    #[cfg(target_arch = "wasm32")]
    fn start(&self, dev: &Device, key: Key) {
        let Some(future) = self.describe(dev, key, |desc| dev.create_render_pipeline_async(desc)) else {
            self.queue.borrow_mut().insert(0, key);
            return;
        };
        let (slots, waiting) = (self.slots.clone(), self.waiting.clone());
        wasm_bindgen_futures::spawn_local(async move {
            let slot = match future.await {
                Ok(pipeline) => Slot::Ready(pipeline),
                Err(error) => Slot::Failed(error),
            };
            slots.borrow_mut().insert(key, slot);
            waiting.set(waiting.get() - 1);
        });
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
