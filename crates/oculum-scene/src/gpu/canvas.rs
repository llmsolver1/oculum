//! A finished picture with what is needed to reuse it, and the warp that shows it from another
//! camera.
use super::ids::basis;
use super::pipelines::{DISTANCE, HDR, Key, OUTPUT};
use super::{Core, View};
use crate::math::V3;
use crate::script::{Camera, Frame};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use wgpu::*;

/// The picture, its depth, the camera it was made with, and a running average while it is being
/// refined. The caller owns it, so there can be one for the screen and one per phase of a
/// heartbeat. Cloning gives another handle to the same picture.
#[derive(Clone)]
pub struct Canvas {
    pub(super) inner: Rc<Inner>,
}
pub(super) struct Inner {
    pub size: [u32; 2],
    color: Texture,
    pub color_view: TextureView,
    depth: Texture,
    pub depth_view: TextureView,
    average: RefCell<Option<(TextureView, [u32; 2])>>,
    samples: Cell<u32>,
    shot: RefCell<Option<Shot>>,
}
/// What the picture shows.
#[derive(Clone)]
pub(super) struct Shot {
    pub key: PictureKey,
    /// A sphere around everything that has depth.
    pub centre: V3,
    pub radius: f32,
}
/// Pictures with equal keys differ only in noise.
pub(super) type PictureKey = (u64, Frame, View);

impl Canvas {
    /// With this many samples a refined picture counts as finished.
    pub const SAMPLES: u32 = 16;

    /// `width` and `height` are the output size in pixels.
    pub fn new(dev: &Device, width: u32, height: u32) -> Canvas {
        let size = [width.max(1), height.max(1)];
        let make = |label, [width, height]: [u32; 2], format| {
            dev.create_texture(&TextureDescriptor {
                label: Some(label),
                size: Extent3d { width, height, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: TextureDimension::D2,
                format,
                usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_SRC,
                view_formats: &[],
            })
        };
        let color = make("canvas", size, OUTPUT);
        let depth = make("canvas depth", size.map(|v| v.div_ceil(2)), DISTANCE);
        Canvas {
            inner: Rc::new(Inner {
                size,
                color_view: color.create_view(&Default::default()),
                depth_view: depth.create_view(&Default::default()),
                color,
                depth,
                average: Default::default(),
                samples: Default::default(),
                shot: Default::default(),
            }),
        }
    }
    pub fn size(&self) -> [u32; 2] {
        self.inner.size
    }
    /// `Rgba8Unorm`, display-encoded sRGB, opaque.
    pub fn color(&self) -> &Texture {
        &self.inner.color
    }
    /// `R32Float` at half size: distance in mm along the view direction, 0 where only backdrop or
    /// see-through parts are. `ids::unproject` turns it into a position.
    pub fn depth(&self) -> &Texture {
        &self.inner.depth
    }
    /// The camera of the picture; `None` before the first one.
    pub fn camera(&self) -> Option<Camera> {
        self.inner.shot.borrow().as_ref().map(|s| s.key.2.camera)
    }
    /// How many samples the picture averages: 0 for a quick picture. See [`Canvas::SAMPLES`].
    pub fn samples(&self) -> u32 {
        self.inner.samples.get()
    }
    pub fn finished(&self) -> bool {
        self.samples() >= Self::SAMPLES
    }
    /// Frees the running average, two thirds of the memory, and keeps the picture. Refining
    /// again starts over.
    pub fn settle(&self) {
        self.inner.average.take();
    }
    /// GPU memory in bytes.
    pub fn bytes(&self) -> u64 {
        let [w, h] = self.inner.size.map(u64::from);
        let average = self.inner.average.borrow().as_ref().map_or(0, |(_, [w, h])| u64::from(*w) * u64::from(*h) * 8);
        w * h * 4 + w.div_ceil(2) * h.div_ceil(2) * 4 + average
    }
}
impl Inner {
    /// Number of the next sample, starting over when the picture has changed.
    pub fn next_sample(&self, key: &PictureKey, render_size: [u32; 2]) -> u32 {
        let same = self.shot.borrow().as_ref().is_some_and(|s| s.key == *key)
            && self.average.borrow().as_ref().is_some_and(|a| a.1 == render_size);
        if same { self.samples.get() + 1 } else { 1 }
    }
    pub fn average(&self, dev: &Device, size: [u32; 2]) -> TextureView {
        let mut slot = self.average.borrow_mut();
        if slot.as_ref().is_none_or(|a| a.1 != size) {
            let texture = dev.create_texture(&TextureDescriptor {
                label: Some("canvas average"),
                size: Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: TextureDimension::D2,
                format: HDR,
                usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            });
            *slot = Some((texture.create_view(&Default::default()), size));
        }
        slot.as_ref().unwrap().0.clone()
    }
    /// The last step of a job has been recorded.
    pub fn done(&self, shot: Shot, samples: u32) {
        self.samples.set(samples);
        *self.shot.borrow_mut() = Some(shot);
    }
}

/// Uniform of `warp.wgsl`.
fn uniform(shot: &Shot, to: &Camera, aspect: f32) -> [[f32; 4]; 10] {
    let view = &shot.key.2;
    let from = &view.camera;
    let row = |v: V3, w: f32| [v.x, v.y, v.z, w];
    let tan = |c: &Camera| (c.fov.to_radians() * 0.5).tan().max(1e-3);
    let ([or, ou, ob], [nr, nu, nb]) = (basis(from), basis(to));
    let middle = (to.eye - shot.centre).dot(nb);
    let near = (middle - shot.radius).max(0.02 * middle.abs()).max(0.5);
    let far = (middle + shot.radius).max(near * 1.01);
    let [centre, edge] = view.background;
    [
        row(from.eye, near),
        row(or, tan(from) * aspect),
        row(ou, tan(from)),
        row(ob, middle.max(near)),
        row(to.eye, far),
        row(nr, tan(to) * aspect),
        row(nu, tan(to)),
        row(nb, aspect),
        [centre[0], centre[1], centre[2], view.exposure.exp2()],
        [edge[0], edge[1], edge[2], super::job::VIGNETTE],
    ]
}

pub(super) fn warp(
    core: &Core,
    dev: &Device,
    queue: &Queue,
    canvas: &Canvas,
    camera: &Camera,
    to: &TextureView,
    format: TextureFormat,
) -> Option<()> {
    let key = Key::Warp(format);
    if !core.pipes.want(dev, &[key]) {
        return None;
    }
    let c = &canvas.inner;
    let shot = c.shot.borrow();
    let rows = uniform(shot.as_ref()?, camera, c.size[0] as f32 / c.size[1] as f32);
    queue.write_buffer(&core.warp, 0, bytemuck::cast_slice(&rows));
    let tex = |binding, view| BindGroupEntry { binding, resource: BindingResource::TextureView(view) };
    let group = dev.create_bind_group(&BindGroupDescriptor {
        label: Some("warp"),
        layout: &core.pipes.layouts.warp,
        entries: &[
            BindGroupEntry { binding: 0, resource: core.warp.as_entire_binding() },
            tex(1, &c.color_view),
            tex(2, &c.depth_view),
            BindGroupEntry { binding: 3, resource: BindingResource::Sampler(&core.clamp) },
        ],
    });
    let mut encoder = dev.create_command_encoder(&Default::default());
    {
        let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
            label: Some("warp"),
            color_attachments: &[Some(RenderPassColorAttachment {
                view: to,
                depth_slice: None,
                resolve_target: None,
                ops: Operations { load: LoadOp::Clear(Color::BLACK), store: StoreOp::Store },
            })],
            ..Default::default()
        });
        pass.set_pipeline(&core.pipes.get(key)?);
        pass.set_bind_group(0, &group, &[]);
        pass.draw(0..3, 0..1);
    }
    queue.submit([encoder.finish()]);
    Some(())
}
