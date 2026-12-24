//! The canvas of the live pictures, and the pictures themselves, all on the worker's device.
//! Showing one costs a fraction of a millisecond, so it is done for every display frame.
use super::{
    phases::Blend,
    reproject::{Eye, Mat4},
    worker::{Fault, compile, texture},
};
use oculum_scene::gpu::Canvas;
use std::{cell::RefCell, rc::Rc};
use web_sys::OffscreenCanvas;
use wgpu::{util::DeviceExt, *};

/// Pictures are kept with 10 bits, so that an average of many stays smooth.
const KEPT: TextureFormat = TextureFormat::Rgb10a2Unorm;
const DEPTH: TextureFormat = TextureFormat::Depth24Plus;
/// Points between two corners of the sheet a picture is drawn on.
const CELL: u32 = 10;
/// Textures that wait for the next picture of their size.
const SPARE: usize = 3;

/// A finished picture.
pub(super) struct Picture {
    own: Own,
    view: TextureView,
    pub size: [u32; 2],
    pub camera: Eye,
    /// Depths as `Mat4` gives them, or distances if `near` is not 0.
    depth: Option<TextureView>,
    near: f32,
    pub space: Option<u32>,
    pub subject: u64,
    pub joins: bool,
    /// The moment it shows, in seconds of the view's clock.
    pub t: f64,
    /// When the page asked for the view that it shows.
    pub asked: f64,
}
/// What keeps the pixels.
enum Own {
    Texture(Texture),
    /// A guide's picture stays where its renderer made it.
    Canvas(Canvas),
}
impl Picture {
    pub(super) fn of_canvas(canvas: Canvas, view: TextureView, depth: TextureView, camera: Eye, near: f32) -> Self {
        Self { size: canvas.size(), own: Own::Canvas(canvas), view, camera, depth: Some(depth), near, space: None, subject: 0, joins: false, t: 0., asked: 0. }
    }
    /// A guide's picture that averages several samples.
    pub(super) fn refined(&self) -> bool {
        matches!(&self.own, Own::Canvas(canvas) if canvas.samples() > 1)
    }
    pub(super) fn canvas(&self) -> Option<Canvas> {
        match &self.own {
            Own::Canvas(canvas) => Some(canvas.clone()),
            Own::Texture(_) => None,
        }
    }
}
impl Drop for Picture {
    fn drop(&mut self) {
        let texture = match &self.own {
            Own::Canvas(canvas) => return super::guides::give_back(canvas.clone()),
            Own::Texture(texture) => texture,
        };
        SPARES.with_borrow_mut(|s| {
            s.push((self.size, texture.clone()));
            if s.len() > SPARE {
                // wgpu's web backend frees memory only when told to.
                s.remove(0).1.destroy();
            }
        });
    }
}
thread_local! {
    static SPARES: RefCell<Vec<([u32; 2], Texture)>> = const { RefCell::new(Vec::new()) };
}

/// What a renderer hands over.
pub(super) struct Painted {
    pub color: TextureView,
    pub size: [u32; 2],
    /// `Mat4` depths, 0 for the backdrop, on any grid.
    pub depth: Option<TextureView>,
    pub camera: Eye,
}

pub(super) struct Screen {
    canvas: OffscreenCanvas,
    out: Out,
    size: [u32; 2],
    format: TextureFormat,
    whole: RenderPipeline,
    moved: RenderPipeline,
    add: RenderPipeline,
    group: BindGroupLayout,
    linear: Sampler,
    depth: Option<TextureView>,
}
enum Out {
    Surface(Surface<'static>),
    /// No WebGPU canvas in a worker (Firefox outside Windows): pictures are read back and
    /// put on a 2D canvas.
    Pixels { context: web_sys::OffscreenCanvasRenderingContext2d, texture: Option<Texture>, busy: Rc<std::cell::Cell<bool>> },
}

/// One picture (or two that are blended) of the stage, from back to front.
pub(super) struct Layer<'a> {
    pub blend: Blend<'a, Rc<Picture>>,
    /// From the picture's camera to the one of now, if it differs.
    pub change: Option<Mat4>,
    pub opacity: f32,
    pub brightness: f32,
    /// Something lies behind it: how much larger the subject has become since. What had to be
    /// stretched too far is left out.
    pub over: Option<f32>,
}

impl Screen {
    pub(super) async fn new(dev: &Device, canvas: OffscreenCanvas) -> Result<Self, String> {
        // Ask first: wgpu treats a missing context as an error of its own.
        let gpu = canvas.get_context("webgpu").ok().flatten().is_some();
        let (out, format) = if gpu {
            let mut desc = InstanceDescriptor::new_without_display_handle();
            desc.backends = Backends::BROWSER_WEBGPU;
            let surface = Instance::new(desc)
                .create_surface(SurfaceTarget::OffscreenCanvas(canvas.clone()))
                .map_err(|e| format!("the stage has no surface: {e}"))?;
            (Out::Surface(surface), TextureFormat::Bgra8Unorm)
        } else {
            use wasm_bindgen::JsCast;
            let context = canvas.get_context("2d").ok().flatten().and_then(|c| c.dyn_into().ok()).ok_or("the stage has no context")?;
            (Out::Pixels { context, texture: None, busy: Rc::default() }, TextureFormat::Rgba8Unorm)
        };
        let module = dev.create_shader_module(include_wgsl!("screen.wgsl"));
        let entry = |binding, visibility, ty| BindGroupLayoutEntry { binding, visibility, ty, count: None };
        let sampled = |filterable| BindingType::Texture {
            sample_type: TextureSampleType::Float { filterable },
            view_dimension: TextureViewDimension::D2,
            multisampled: false,
        };
        let group = dev.create_bind_group_layout(&BindGroupLayoutDescriptor {
            label: Some("Stage"),
            entries: &[
                entry(0, ShaderStages::VERTEX_FRAGMENT, BindingType::Buffer { ty: BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None }),
                entry(1, ShaderStages::FRAGMENT, sampled(true)),
                entry(2, ShaderStages::FRAGMENT, sampled(true)),
                entry(3, ShaderStages::VERTEX, sampled(false)),
                entry(4, ShaderStages::FRAGMENT, BindingType::Sampler(SamplerBindingType::Filtering)),
            ],
        });
        let layout = dev.create_pipeline_layout(&PipelineLayoutDescriptor { label: Some("Stage"), bind_group_layouts: &[Some(&group)], immediate_size: 0 });
        let make = |vertex: &'static str, format, blend, depth: Option<bool>| {
            compile(dev, &RenderPipelineDescriptor {
                label: Some(vertex),
                layout: Some(&layout),
                cache: None,
                multiview_mask: None,
                vertex: VertexState { module: &module, entry_point: Some(vertex), compilation_options: Default::default(), buffers: &[] },
                primitive: Default::default(),
                multisample: Default::default(),
                depth_stencil: depth.map(|test| DepthStencilState {
                    format: DEPTH,
                    depth_write_enabled: Some(test),
                    depth_compare: Some(if test { CompareFunction::GreaterEqual } else { CompareFunction::Always }),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                fragment: Some(FragmentState {
                    module: &module,
                    entry_point: Some("show"),
                    compilation_options: Default::default(),
                    targets: &[Some(ColorTargetState { format, blend: Some(blend), write_mask: ColorWrites::ALL })],
                }),
            })
        };
        let part = |src_factor, dst_factor| BlendComponent { src_factor, dst_factor, operation: BlendOperation::Add };
        let share = part(BlendFactor::Constant, BlendFactor::OneMinusConstant);
        let over = BlendState { color: part(BlendFactor::SrcAlpha, BlendFactor::OneMinusSrcAlpha), alpha: part(BlendFactor::One, BlendFactor::OneMinusSrcAlpha) };
        // They compile side by side.
        let whole = make("whole", format, over, Some(false));
        let moved = make("moved", format, over, Some(true));
        let add = make("whole", KEPT, BlendState { color: share, alpha: share }, None);
        Ok(Self {
            whole: whole.await?,
            moved: moved.await?,
            add: add.await?,
            linear: dev.create_sampler(&SamplerDescriptor { mag_filter: FilterMode::Linear, min_filter: FilterMode::Linear, ..Default::default() }),
            canvas,
            out,
            size: [0, 0],
            format,
            group,
            depth: None,
        })
    }

    fn bind(&self, dev: &Device, uniform: &[f32; 28], one: &TextureView, two: &TextureView, depth: &TextureView) -> BindGroup {
        let bytes: Vec<u8> = uniform.iter().flat_map(|v| v.to_le_bytes()).collect();
        let buffer = dev.create_buffer_init(&util::BufferInitDescriptor { label: Some("Look"), contents: &bytes, usage: BufferUsages::UNIFORM });
        let view = |binding, v| BindGroupEntry { binding, resource: BindingResource::TextureView(v) };
        dev.create_bind_group(&BindGroupDescriptor {
            label: None,
            layout: &self.group,
            entries: &[
                BindGroupEntry { binding: 0, resource: buffer.as_entire_binding() },
                view(1, one),
                view(2, two),
                view(3, depth),
                BindGroupEntry { binding: 4, resource: BindingResource::Sampler(&self.linear) },
            ],
        })
    }

    /// Keeps a painted picture, or adds it to `base` as sample number `sample`.
    pub(super) fn keep(&self, dev: &Device, enc: &mut CommandEncoder, painted: Painted, base: Option<&Rc<Picture>>, sample: u32, about: impl FnOnce(&mut Picture)) -> Rc<Picture> {
        let picture = base.filter(|b| sample > 1 && b.size == painted.size).cloned().unwrap_or_else(|| {
            let spare = SPARES.with_borrow_mut(|s| s.iter().position(|(size, _)| *size == painted.size).map(|i| s.remove(i).1));
            let texture = spare.unwrap_or_else(|| texture(dev, KEPT, painted.size, TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING));
            let mut picture = Picture {
                view: texture.create_view(&Default::default()),
                own: Own::Texture(texture),
                size: painted.size,
                camera: painted.camera,
                depth: painted.depth.clone(),
                near: 0.,
                space: None,
                subject: 0,
                joins: false,
                t: 0.,
                asked: 0.,
            };
            about(&mut picture);
            Rc::new(picture)
        });
        let first = base.is_none_or(|b| !Rc::ptr_eq(b, &picture));
        let bind = self.bind(dev, &look(None, [0., 1., 1., 0.], [1., 1., 0., 0.], [0.; 4]), &painted.color, &painted.color, &painted.color);
        let mut pass = enc.begin_render_pass(&RenderPassDescriptor {
            label: Some("Keep"),
            color_attachments: &[Some(RenderPassColorAttachment {
                view: &picture.view,
                depth_slice: None,
                resolve_target: None,
                ops: Operations { load: if first { LoadOp::Clear(Color::BLACK) } else { LoadOp::Load }, store: StoreOp::Store },
            })],
            ..Default::default()
        });
        let share = if first { 1. } else { 1. / f64::from(sample) };
        pass.set_blend_constant(Color { r: share, g: share, b: share, a: share });
        pass.set_pipeline(&self.add);
        pass.set_bind_group(0, &bind, &[]);
        pass.draw(0..3, 0..1);
        drop(pass);
        picture
    }

    /// Draws the stage for this display frame.
    pub(super) fn show(&mut self, dev: &Device, queue: &Queue, size: [u32; 2], layers: &[Layer]) -> Result<(), Fault> {
        if self.size != size {
            self.size = size;
            self.canvas.set_width(size[0]);
            self.canvas.set_height(size[1]);
            if let Out::Surface(surface) = &self.out {
                surface.configure(dev, &SurfaceConfiguration {
                    usage: TextureUsages::RENDER_ATTACHMENT,
                    format: self.format,
                    width: size[0],
                    height: size[1],
                    present_mode: PresentMode::Fifo,
                    desired_maximum_frame_latency: 1,
                    alpha_mode: CompositeAlphaMode::Opaque,
                    view_formats: vec![],
                    color_space: Default::default(),
                });
            }
            self.depth = Some(texture(dev, DEPTH, size, TextureUsages::RENDER_ATTACHMENT).create_view(&Default::default()));
        }
        let mut frame = None;
        let target = match &mut self.out {
            Out::Surface(surface) => match surface.get_current_texture() {
                CurrentSurfaceTexture::Success(f) | CurrentSurfaceTexture::Suboptimal(f) => frame.insert(f).texture.create_view(&Default::default()),
                _ => return Err(Fault::Device("the stage lost its canvas".into())),
            },
            // The last one is still on its way back.
            Out::Pixels { busy, .. } if busy.get() => return Ok(()),
            Out::Pixels { texture: slot, .. } => {
                if slot.as_ref().is_none_or(|t| [t.width(), t.height()] != size) {
                    *slot = Some(texture(dev, self.format, size, TextureUsages::RENDER_ATTACHMENT | TextureUsages::COPY_SRC));
                }
                slot.as_ref().unwrap().create_view(&Default::default())
            }
        };
        let mut enc = dev.create_command_encoder(&Default::default());
        for (i, layer) in layers.iter().enumerate() {
            let p = layer.blend.picture;
            let (two, share) = layer.blend.next.map_or((p, 0.), |(p, share)| (p, share));
            let cells = [size[0].div_ceil(CELL).clamp(8, 200), size[1].div_ceil(CELL).clamp(8, 200)];
            let grid = [cells[0] as f32, cells[1] as f32, p.near, if p.depth.is_some() { 1. } else { 0. }];
            let uniform = look(layer.change, [share, layer.opacity, layer.brightness, 1.], grid, [size[0] as f32, size[1] as f32, layer.over.unwrap_or(1.), f32::from(u8::from(layer.over.is_some() && layer.change.is_some()))]);
            let bind = self.bind(dev, &uniform, &p.view, &two.view, p.depth.as_ref().unwrap_or(&p.view));
            let mut pass = enc.begin_render_pass(&RenderPassDescriptor {
                label: Some("Stage"),
                color_attachments: &[Some(RenderPassColorAttachment {
                    view: &target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: Operations { load: if i == 0 { LoadOp::Clear(Color::BLACK) } else { LoadOp::Load }, store: StoreOp::Store },
                })],
                depth_stencil_attachment: Some(RenderPassDepthStencilAttachment {
                    view: self.depth.as_ref().unwrap(),
                    depth_ops: Some(Operations { load: LoadOp::Clear(0.), store: StoreOp::Discard }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            pass.set_bind_group(0, &bind, &[]);
            if layer.change.is_some() {
                pass.set_pipeline(&self.moved);
                pass.draw(0..6 * (cells[0] + 2) * (cells[1] + 2), 0..1);
            } else {
                pass.set_pipeline(&self.whole);
                pass.draw(0..3, 0..1);
            }
        }
        if let Out::Pixels { context, texture: Some(texture), busy } = &self.out {
            let read = super::worker::Readback::new(dev, &mut enc, texture, size, 4);
            queue.submit([enc.finish()]);
            busy.set(true);
            let (context, busy) = (context.clone(), busy.clone());
            wasm_bindgen_futures::spawn_local(async move {
                if let Ok(pixels) = read.bytes().await {
                    let image = web_sys::ImageData::new_with_u8_clamped_array_and_sh(wasm_bindgen::Clamped(&pixels), size[0], size[1]);
                    if let Ok(image) = image {
                        let _ = context.put_image_data(&image, 0., 0.);
                    }
                }
                busy.set(false);
                super::stage::repaint();
            });
        } else {
            // The browser takes the canvas over at the end of this task.
            queue.submit([enc.finish()]);
        }
        drop(frame);
        Ok(())
    }
}
/// `Look` in `screen.wgsl`.
fn look(change: Option<Mat4>, mixing: [f32; 4], grid: [f32; 4], place: [f32; 4]) -> [f32; 28] {
    let mut all = [0.; 28];
    let values = change.unwrap_or(Mat4::ID).0.into_iter().flatten().chain(mixing).chain(grid).chain(place);
    all.iter_mut().zip(values).for_each(|(a, v)| *a = v);
    all
}
/// The device was lost, and every texture with it.
pub(super) fn forget_spares() {
    SPARES.take();
}
