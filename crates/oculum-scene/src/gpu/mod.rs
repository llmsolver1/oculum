//! The scene renderer. See the crate README for how to drive it.
pub mod ids;
mod job;
mod noise;
mod pipelines;
mod pose;
mod readback;
pub mod shaders;
mod stock;
mod targets;
mod upload;

pub use ids::{Anchor, Hit, IdMap, Spot};
pub use job::{IdRead, Job, Progress};
pub use readback::TimeRead;
pub use shaders::Counts;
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

#[derive(Clone, Debug, PartialEq)]
pub struct View {
    /// Output size in pixels.
    pub width: u32,
    pub height: u32,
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
    /// 0 draws a new picture. While nothing changes, 1, 2, 3 … add to a finer average.
    pub sample: u32,
    /// Also make the id picture for labels and picking.
    pub ids: bool,
    /// Split the work into pieces of this size; `None` does it all in one step.
    pub slice: Option<Slice>,
}
impl Default for View {
    fn default() -> Self {
        View {
            width: 1280,
            height: 720,
            camera: Camera::default(),
            highlight: 0,
            highlight_strength: 1.,
            exposure: 0.,
            background: [[0.040, 0.050, 0.064], [0.0045, 0.0060, 0.0090]],
            quality: Quality::DESKTOP,
            time: 0.,
            sample: 0,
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
    /// Which of the two output textures the newest job writes.
    side: Cell<usize>,
    /// The picture the running average belongs to.
    still: RefCell<Option<(u64, Frame, View)>>,
    readbacks: RefCell<Vec<Buffer>>,
    clock: Option<readback::Clock>,
    empty: BindGroup,
    clamp: Sampler,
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
            side: Default::default(),
            still: Default::default(),
            readbacks: Default::default(),
            clock: readback::Clock::new(dev, queue),
            empty,
            clamp: dev.create_sampler(&stock::linear(AddressMode::ClampToEdge)),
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
    /// Makes the buffers and starts compiling the shaders this scene needs at `quality`.
    pub fn upload(&self, dev: &Device, queue: &Queue, scene: &Scene, quality: &Quality) -> SceneGpu {
        let kinds: Vec<u32> = scene.materials.iter().map(|m| m.surface as u32).collect();
        self.core.pipes.want(dev, &job::keys(&kinds, quality));
        SceneGpu::new(dev, queue, &self.core.pipes, scene)
    }
    /// Plans one picture. `None` until the scene is uploaded and its shaders are compiled; call
    /// [`Renderer::poll`] and try again. A new job ends the one before it.
    pub fn begin(&self, dev: &Device, scene: &SceneGpu, frame: &Frame, view: &View) -> Option<Job> {
        job::begin(&self.core, dev, scene, frame, view)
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
