//! The scene renderer. See the crate README for how to drive it.
mod canvas;
pub mod ids;
mod job;
mod noise;
mod pipelines;
mod plan;
mod pose;
mod prepared;
mod readback;
pub mod reuse;
pub mod shaders;
mod stock;
mod targets;
mod upload;

pub use canvas::Canvas;
pub use ids::{Anchor, Hit, IdMap, Spot};
pub use job::{IdRead, Job, Progress};
pub use plan::Piece;
pub use prepared::{Look, Prepared};
pub use readback::TimeRead;
pub use reuse::Lamp;
pub use shaders::Counts;
pub use stock::volumes as noise;
pub use upload::SceneGpu;

use crate::format::Scene;
use crate::script::{Camera, Frame};
use pipelines::{Key, Pipelines};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use wgpu::*;

/// What a picture costs. Changing it compiles other shaders and makes new textures.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quality {
    /// Render size divided by output size.
    pub scale: f32,
    /// Samples per pixel at edges: 1 or 4.
    pub samples: u32,
    /// Width of the shadow map in texels.
    pub shadow: u32,
    /// Glow around very bright highlights.
    pub bloom: bool,
    pub counts: Counts,
}
impl Quality {
    pub const DESKTOP: Quality = Quality { scale: 1., samples: 4, shadow: 2048, bloom: true, counts: Counts::HIGH };
    pub const PHONE: Quality = Quality { scale: 1., samples: 4, shadow: 1024, bloom: true, counts: Counts::MEDIUM };
    /// Cheapest way to a finished average. A single sample is too noisy to show.
    pub const FILM: Quality = Quality { scale: 1., samples: 4, shadow: 2048, bloom: true, counts: Counts::FILM };
    /// For weak or hot devices.
    pub const LIGHT: Quality = Quality { scale: 0.8, samples: 4, shadow: 1024, bloom: false, counts: Counts::LOW };
}

/// Limits for one `Job::step`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slice {
    /// Triangles drawn without shading.
    pub triangles: u32,
    /// Pixels shaded.
    pub pixels: u32,
}

/// Draws only some tiles again and keeps the others from the picture before. They have to be the
/// same as they would be now: see [`reuse::facts`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tiles {
    /// Side of a tile in pixels of the render size.
    pub side: u32,
    /// One for each tile, row by row: it is new.
    pub stale: Vec<bool>,
    /// [`Job::number`] of the picture before. If another picture was drawn since, all is new.
    pub after: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct View {
    /// With the user's orbit already applied.
    pub camera: Camera,
    /// Label to mark (`Frame::label` values), or 0, and how strongly, 0 to 1.
    pub highlight: u32,
    pub highlight_strength: f32,
    /// In stops; 0 is neutral.
    pub exposure: f32,
    /// Linear backdrop colours, middle and edge.
    pub background: [[f32; 3]; 2],
    pub quality: Quality,
    /// Seconds. Moves the film grain; the pose comes from the `Frame`.
    pub time: f32,
    /// Adds one more sample to the canvas's running average instead of drawing a quick picture.
    /// The average starts over by itself when anything in the picture has changed.
    pub refine: bool,
    /// It is replaced within moments, while a hand turns the view: coarser shadows.
    pub brief: bool,
    /// A lamp that stays in the scene. Without one it turns with the camera.
    pub lamp: Option<Lamp>,
    pub tiles: Option<Tiles>,
    /// Also make the id picture for labels and picking.
    pub ids: bool,
    /// Split the work into pieces of this size; `None` does it all in one step.
    pub slice: Option<Slice>,
}
impl Default for View {
    fn default() -> Self {
        View {
            camera: Camera::default(),
            highlight: 0,
            highlight_strength: 1.,
            exposure: 0.,
            background: [[0.040, 0.050, 0.064], [0.0045, 0.0060, 0.0090]],
            quality: Quality::DESKTOP,
            time: 0.,
            refine: false,
            brief: false,
            lamp: None,
            tiles: None,
            ids: false,
            slice: None,
        }
    }
}

pub(crate) struct Core {
    pipes: Pipelines,
    stock: RefCell<stock::Stock>,
    targets: RefCell<Option<Rc<targets::Targets>>>,
    /// Number of the newest job. Older jobs stop.
    job: Cell<u64>,
    readbacks: RefCell<Vec<Buffer>>,
    clock: Option<readback::Clock>,
    empty: BindGroup,
    clamp: Sampler,
    /// Uniform of the warp.
    warp: Buffer,
}

pub struct Renderer {
    core: Rc<Core>,
}

impl Renderer {
    /// Returns at once. Call [`Renderer::poll`] until [`Renderer::ready`].
    pub fn new(dev: &Device, queue: &Queue) -> Renderer {
        let pipes = Pipelines::new(dev);
        let stock = RefCell::new(stock::Stock::new(dev, queue, &pipes));
        let empty = dev.create_bind_group(&BindGroupDescriptor {
            label: Some("empty"),
            layout: &pipes.layouts.empty,
            entries: &[],
        });
        let core = Core {
            stock,
            targets: Default::default(),
            job: Default::default(),
            readbacks: Default::default(),
            clock: readback::Clock::new(dev, queue),
            empty,
            clamp: dev.create_sampler(&stock::linear(AddressMode::ClampToEdge)),
            warp: dev.create_buffer(&BufferDescriptor {
                label: Some("warp"),
                size: 160,
                usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            pipes,
        };
        Renderer { core: Rc::new(core) }
    }
    /// One small piece of start-up work or shader compilation. Cheap when there is nothing to do.
    pub fn poll(&self, dev: &Device, queue: &Queue) {
        self.core.pipes.poll(dev);
        let mut stock = self.core.stock.borrow_mut();
        if !stock.ready() {
            stock.poll(dev, queue, &self.core.pipes);
        }
    }
    /// Textures are made and every pipeline asked for so far is compiled.
    pub fn ready(&self) -> bool {
        self.core.stock.borrow().ready() && self.core.pipes.waiting() == 0
    }
    /// Start-up work and pipelines left, for a progress bar.
    pub fn remaining(&self) -> usize {
        let (done, total) = self.core.stock.borrow().progress();
        total - done + self.core.pipes.waiting()
    }
    /// The first shader error, if any. Pictures that need that shader are never drawn.
    pub fn error(&self) -> Option<String> {
        self.core.pipes.error()
    }
    /// Makes the buffers. [`Renderer::begin`] asks for the shaders that a picture needs.
    pub fn upload(&self, dev: &Device, queue: &Queue, scene: &Scene) -> SceneGpu {
        SceneGpu::new(dev, queue, &self.core.pipes, scene, [scene.vertices.len(), scene.indices.len() * 4])
    }
    /// The same for a scene whose data is not in this memory: see [`SceneGpu::wants`].
    pub fn take(&self, dev: &Device, queue: &Queue, ready: &Prepared) -> SceneGpu {
        let mut gpu = SceneGpu::new(dev, queue, &self.core.pipes, &ready.scene, ready.sizes);
        gpu.measured(&ready.scene, ready.reaches.clone());
        gpu
    }
    /// Compiles what a picture with these looks needs, before anything else. Returns how many
    /// pipelines are ready, and how many it takes.
    pub fn prepare(&self, dev: &Device, looks: &[Look], quality: &Quality) -> [usize; 2] {
        let keys = job::keys(looks, quality, false);
        self.core.pipes.want(dev, &keys);
        [keys.len() - self.core.pipes.missing(&keys), keys.len()]
    }
    /// Whether a picture with these looks could be drawn now.
    pub fn can(&self, looks: &[Look], quality: &Quality) -> bool {
        self.core.pipes.missing(&job::keys(looks, quality, false)) == 0
    }
    /// Compiles what later pictures need, in this order and one by one, while nothing waits for a shader,
    /// instead of what was expected before. Goes on with every [`Renderer::poll`].
    pub fn expect(&self, looks: &[Look], quality: &Quality) {
        self.core.pipes.expect(&job::keys(looks, quality, true));
    }
    /// The browser is at work on a pipeline.
    pub fn compiling(&self) -> bool {
        self.core.pipes.compiling()
    }
    /// A clock in ms, to notice a browser that compiles slowly, or for longer than `patience` not at all.
    pub fn clock(&self, now: fn() -> f64, patience: f64) {
        self.core.pipes.patience.set(patience);
        self.core.pipes.clock.set(now);
    }
    /// Textures that never change are made.
    pub fn stocked(&self) -> bool {
        self.core.stock.borrow().ready()
    }
    /// The noise comes from another thread, with [`Renderer::give_noise`].
    pub fn wait_for_noise(&self) {
        self.core.stock.borrow_mut().wait_for_noise();
    }
    pub fn needs_noise(&self) -> bool {
        self.core.stock.borrow().needs_noise()
    }
    pub fn give_noise(&self, bytes: Vec<u8>) {
        self.core.stock.borrow_mut().give(bytes);
    }
    /// Plans one picture into `canvas`. `None` until the scene is uploaded and its shaders are
    /// compiled; call [`Renderer::poll`] and try again. A new job ends the one before it. The
    /// canvas changes only in the last step, so dropping a job leaves the old picture whole.
    pub fn begin(&self, dev: &Device, scene: &SceneGpu, frame: &Frame, view: &View, canvas: &Canvas) -> Option<Job> {
        job::begin(&self.core, dev, scene, frame, view, canvas)
    }
    /// Shows `canvas` as seen from `camera` in one cheap pass, while a new picture is being made.
    /// What was hidden is filled from beside it. `to` may have any size with the shape of the
    /// canvas and any format that is not `Srgb`, because the canvas is already encoded. `None` while
    /// the shader compiles or before the canvas has a picture.
    pub fn warp(
        &self,
        dev: &Device,
        queue: &Queue,
        canvas: &Canvas,
        camera: &Camera,
        to: &TextureView,
        format: TextureFormat,
    ) -> Option<()> {
        canvas::warp(&self.core, dev, queue, canvas, camera, to, format)
    }
    /// Draws a finished picture into a canvas texture of any size. `None` while the shader for
    /// this format compiles.
    pub fn blit(&self, dev: &Device, queue: &Queue, from: &Texture, to: &TextureView, format: TextureFormat) -> Option<()> {
        let key = Key::Copy(format);
        if !self.core.pipes.want(dev, &[key]) {
            return None;
        }
        let targets = self.core.targets.borrow().clone()?;
        let source = from.create_view(&Default::default());
        let view = |binding, view| BindGroupEntry { binding, resource: BindingResource::TextureView(view) };
        let group = dev.create_bind_group(&BindGroupDescriptor {
            label: Some("copy"),
            layout: &self.core.pipes.layouts.post,
            entries: &[
                view(0, &source),
                view(1, &source),
                view(2, &source),
                view(3, &source),
                view(4, &targets.half_depth),
                BindGroupEntry { binding: 5, resource: BindingResource::Sampler(&self.core.clamp) },
            ],
        });
        let mut encoder = dev.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
                label: Some("copy"),
                color_attachments: &[Some(RenderPassColorAttachment {
                    view: to,
                    depth_slice: None,
                    resolve_target: None,
                    ops: Operations { load: LoadOp::Clear(Color::BLACK), store: StoreOp::Store },
                })],
                ..Default::default()
            });
            pass.set_pipeline(&self.core.pipes.get(key)?);
            pass.set_bind_group(0, &self.core.empty, &[]);
            pass.set_bind_group(1, &group, &[]);
            pass.draw(0..3, 0..1);
        }
        queue.submit([encoder.finish()]);
        Some(())
    }
}
