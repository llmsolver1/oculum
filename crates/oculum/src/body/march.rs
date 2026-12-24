//! Ray-marched explore scenes in the render worker: one full-screen shader per chain, drawn in
//! tiles that each take about [`step_ms`].
use super::{
    reproject::{self, MARCH_NEAR},
    screen::Painted,
    tiles::{Pace, Tiles},
    wire::*,
    worker::{Clock, Fault, Flight, Readback, Slice, compile, sampled_pass, step_ms, texture, wake},
};
use std::{cell::RefCell, collections::HashMap};
use wasm_bindgen_futures::spawn_local;
use wgpu::{util::DeviceExt, *};

/// Cells across the grids of labels and depths.
const CELLS: u32 = 144;

/// A pipeline on its way.
enum Pipe {
    None,
    Compiling,
    /// `used`: it has drawn before. Drivers finish compiling at the first draw.
    Ready { pipe: RenderPipeline, used: bool },
    Failed(String),
}
struct Shader {
    source: String,
    pipe: Pipe,
    pace: Pace,
}
struct Small {
    surface: RenderPipeline,
    distance: RenderPipeline,
}
thread_local! {
    static SHADERS: RefCell<HashMap<u32, Shader>> = RefCell::default();
    static SMALL: RefCell<Option<Small>> = const { RefCell::new(None) };
    /// The points of the last picture, by shader and scene.
    static POINTS: RefCell<((u32, u32), Vec<Seen>)> = const { RefCell::new(((0, 0), Vec::new())) };
}

pub(super) fn add(key: u32, source: String) {
    SHADERS.with_borrow_mut(|s| {
        s.entry(key).or_insert(Shader { source, pipe: Pipe::None, pace: Pace::default() });
    });
}
pub(super) fn forget_device() {
    SMALL.set(None);
    SHADERS.with_borrow_mut(|s| s.values_mut().for_each(|s| s.pipe = Pipe::None));
}

/// The pipeline of a scene shader and whether it has been used, or `None` while it compiles.
pub(super) fn pipeline(dev: &Device, key: u32) -> Result<Option<(RenderPipeline, bool)>, Fault> {
    let source = SHADERS.with_borrow_mut(|shaders| {
        let Some(shader) = shaders.get_mut(&key) else {
            return Err(Fault::View("This 3D view is unknown to the renderer.".into()));
        };
        match &mut shader.pipe {
            Pipe::Ready { pipe, used } => Ok(Err(Some((pipe.clone(), *used)))),
            Pipe::Compiling => Ok(Err(None)),
            Pipe::Failed(message) => {
                let message = std::mem::take(message);
                shader.pipe = Pipe::None;
                Err(Fault::Device(message))
            }
            Pipe::None => {
                shader.pipe = Pipe::Compiling;
                Ok(Ok(shader.source.clone()))
            }
        }
    })?;
    let source = match source {
        Ok(source) => source,
        Err(known) => return Ok(known),
    };
    let module = dev.create_shader_module(ShaderModuleDescriptor {
        label: Some("Scene"),
        source: ShaderSource::Wgsl(format!("{}\n{source}", include_str!("zoom/frame.wgsl")).into()),
    });
    let pending = compile(dev, &RenderPipelineDescriptor {
        label: Some("Scene"),
        layout: None,
        cache: None,
        multiview_mask: None,
        vertex: VertexState { module: &module, entry_point: Some("frame_vs"), compilation_options: Default::default(), buffers: &[] },
        primitive: Default::default(),
        multisample: Default::default(),
        depth_stencil: None,
        fragment: Some(FragmentState {
            module: &module,
            entry_point: Some("frame_fs"),
            compilation_options: Default::default(),
            targets: &[Some(TextureFormat::Rgba8Unorm.into()), Some(TextureFormat::Rgba16Float.into())],
        }),
    });
    let dev = dev.clone();
    spawn_local(async move {
        let result = pending.await;
        SHADERS.with_borrow_mut(|shaders| {
            // A pipeline of a device that has been replaced meanwhile is of no use.
            if let Some(shader) = shaders.get_mut(&key).filter(|s| matches!(s.pipe, Pipe::Compiling) && super::gpu::is_current(&dev)) {
                shader.pipe = match result {
                    Ok(pipe) => Pipe::Ready { pipe, used: false },
                    Err(message) => Pipe::Failed(format!("the scene shader did not compile: {message}")),
                };
            }
        });
        wake();
    });
    Ok(None)
}

/// A picture being drawn.
pub(super) struct March {
    shader: u32,
    /// Its number in the shader.
    scene: u32,
    params: Params,
    size: [u32; 2],
    uniform: Buffer,
    color: Texture,
    surface: Texture,
    tiles: Tiles,
    timed: bool,
    want_labels: bool,
    labels: Option<Readback>,
    depth: Option<TextureView>,
    /// Pixels of each tile on its way, and whether the pipeline had been used before.
    flight: Flight<(u32, bool)>,
}
impl Drop for March {
    fn drop(&mut self) {
        self.uniform.destroy();
        self.color.destroy();
        self.surface.destroy();
    }
}
impl March {
    pub(super) fn new(dev: &Device, shader: u32, params: &Params, size: [u32; 2], shift: [f32; 2], labels: bool) -> Self {
        let camera = *params;
        let mut params = *params;
        // One sample; the stage averages many pictures, each shifted by a part of a pixel.
        params[1][1] = 0.1;
        for i in 0..2 {
            params[9][i] += shift[i] / size[i] as f32;
        }
        params[15] = [size[0] as f32, size[1] as f32, size[0] as f32, size[1] as f32];
        let bytes: Vec<u8> = params.iter().flatten().flat_map(|v| v.to_le_bytes()).collect();
        let usage = TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING;
        Self {
            shader,
            scene: params[0][2].to_bits(),
            params: camera,
            size,
            uniform: dev.create_buffer_init(&util::BufferInitDescriptor { label: Some("Scene uniforms"), contents: &bytes, usage: BufferUsages::UNIFORM }),
            color: texture(dev, TextureFormat::Rgba8Unorm, size, usage),
            surface: texture(dev, TextureFormat::Rgba16Float, size, usage),
            tiles: Tiles::new(size),
            timed: true,
            want_labels: labels,
            labels: None,
            depth: None,
            flight: Flight::default(),
        }
    }
    /// Sends the next tile, and waits for the oldest on its way.
    pub(super) async fn step(&mut self, dev: &Device, queue: &Queue) -> Result<Slice, Fault> {
        let Some((pipe, used)) = pipeline(dev, self.shader)? else { return Ok(Slice::Wait(Phase::Preparing)) };
        super::worker::first_use(!used);
        while self.flight.has_room() && !self.tiles.done() {
            self.tile(dev, queue, &pipe, used).await?;
        }
        let Some((ms, (pixels, used))) = self.flight.land().await? else { return Ok(Slice::Done(0.)) };
        SHADERS.with_borrow_mut(|s| {
            let Some(s) = s.get_mut(&self.shader) else { return };
            if used {
                s.pace.observe(pixels, ms, step_ms());
            } else if let Pipe::Ready { used, .. } = &mut s.pipe {
                *used = true;
            }
        });
        self.timed &= used;
        super::worker::first_use(false);
        let done = self.tiles.done() && self.flight.is_empty();
        Ok(if done { Slice::Done(ms) } else { Slice::More(ms, self.tiles.finished()) })
    }
    /// Draws a tile. The last one also makes the small copies.
    async fn tile(&mut self, dev: &Device, queue: &Queue, pipe: &RenderPipeline, used: bool) -> Result<(), Fault> {
        let pace = SHADERS.with_borrow(|s| s.get(&self.shader).map_or_else(Pace::default, |s| s.pace));
        let first = self.tiles.finished() == 0.;
        // The first draw of a pipeline can include compiling: keep that tile small, and do not
        // judge the device by it.
        let [x, y, w, h] = self.tiles.next(if used { pace.pixels() } else { Pace::default().pixels() });
        let bind = dev.create_bind_group(&BindGroupDescriptor {
            label: None,
            layout: &pipe.get_bind_group_layout(0),
            entries: &[BindGroupEntry { binding: 0, resource: self.uniform.as_entire_binding() }],
        });
        let clock = Clock::get(dev);
        let mut enc = dev.create_command_encoder(&Default::default());
        let views = [&self.color, &self.surface].map(|t| t.create_view(&Default::default()));
        let attach = |view| {
            let load = if first { LoadOp::Clear(Color::TRANSPARENT) } else { LoadOp::Load };
            Some(RenderPassColorAttachment { view, depth_slice: None, resolve_target: None, ops: Operations { load, store: StoreOp::Store } })
        };
        {
            let mut pass = enc.begin_render_pass(&RenderPassDescriptor {
                label: Some("Tile"),
                color_attachments: &[attach(&views[0]), attach(&views[1])],
                timestamp_writes: clock.as_ref().and_then(|c| c.writes(0, 1)),
                ..Default::default()
            });
            pass.set_viewport(0., 0., self.size[0] as f32, self.size[1] as f32, 0., 1.);
            pass.set_scissor_rect(x, y, w, h);
            pass.set_pipeline(pipe);
            pass.set_bind_group(0, &bind, &[]);
            pass.draw(0..3, 0..1);
        }
        if self.tiles.done() {
            self.small_copies(dev, &mut enc, &views[1]).await?;
        }
        self.flight.send(queue, enc, clock, (w * h, used));
        Ok(())
    }
    async fn small_copies(&mut self, dev: &Device, enc: &mut CommandEncoder, surface: &TextureView) -> Result<(), Fault> {
        if SMALL.with_borrow(Option::is_none) {
            let small = Small {
                surface: sampled_pass(dev, "surface_fs", TextureFormat::Rgba16Float, false).await.map_err(Fault::Device)?,
                distance: sampled_pass(dev, "distance_fs", TextureFormat::R32Float, false).await.map_err(Fault::Device)?,
            };
            SMALL.set(Some(small));
        }
        let cells = [CELLS, (CELLS * self.size[1]).div_ceil(self.size[0].max(1)).clamp(1, 480)];
        let u = |i: usize| self.params[i / 4][i % 4];
        let eye = [u(8), u(9), u(10)];
        let forward: [f32; 3] = std::array::from_fn(|i| u(11 + i) - eye[i]);
        let length = forward.iter().map(|v| v * v).sum::<f32>().sqrt().max(1e-6);
        let camera: Vec<u8> = eye.into_iter().chain([MARCH_NEAR]).chain(forward.map(|v| v / length)).chain([0.]).flat_map(f32::to_le_bytes).collect();
        let camera = dev.create_buffer_init(&util::BufferInitDescriptor { label: None, contents: &camera, usage: BufferUsages::UNIFORM });
        SMALL.with_borrow(|small| {
            let small = small.as_ref().unwrap();
            let mut copy = |pipe: &RenderPipeline, format, extra| {
                let out = texture(dev, format, cells, TextureUsages::RENDER_ATTACHMENT | extra);
                let mut entries = vec![BindGroupEntry { binding: 2, resource: BindingResource::TextureView(surface) }];
                if format == TextureFormat::R32Float {
                    entries.push(BindGroupEntry { binding: 3, resource: camera.as_entire_binding() });
                }
                let bind = dev.create_bind_group(&BindGroupDescriptor { label: None, layout: &pipe.get_bind_group_layout(0), entries: &entries });
                super::worker::whole_pass(enc, &out.create_view(&Default::default()), pipe, &bind, None);
                out
            };
            self.depth = Some(copy(&small.distance, TextureFormat::R32Float, TextureUsages::TEXTURE_BINDING).create_view(&Default::default()));
            if self.want_labels {
                let out = copy(&small.surface, TextureFormat::Rgba16Float, TextureUsages::COPY_SRC);
                self.labels = Some(Readback::new(dev, enc, &out, cells, 8));
            }
        });
        Ok(())
    }
    pub(super) fn painted(&self) -> Painted {
        Painted {
            color: self.color.create_view(&Default::default()),
            size: self.size,
            depth: self.depth.clone(),
            camera: reproject::march(&self.params),
        }
    }
    pub(super) fn timed(&self) -> bool {
        self.timed
    }
    /// The visible materials, once they are back from the GPU.
    pub(super) async fn labels(&mut self) -> Result<Option<Vec<Seen>>, Fault> {
        let Some(read) = self.labels.take() else { return Ok(None) };
        let size = read.size;
        let bytes = read.bytes().await?;
        let half: Vec<f32> = bytes.as_chunks::<2>().0.iter().map(|b| half_to_f32(u16::from_le_bytes(*b))).collect();
        let cells: Vec<_> = half.as_chunks::<4>().0.iter().map(|c| ([c[0], c[1], c[2]], c[3])).collect();
        let of = (self.shader, self.scene);
        Ok(Some(POINTS.with_borrow_mut(|(last, points)| {
            if std::mem::replace(last, of) != of {
                points.clear();
            }
            *points = seen(&cells, size, points);
            points.clone()
        })))
    }
}

fn half_to_f32(bits: u16) -> f32 {
    let sign = f32::from_bits((u32::from(bits) >> 15) << 31 | 1f32.to_bits());
    let exp = i32::from((bits >> 10) & 0x1f);
    let frac = f32::from(bits & 0x3ff) / 1024.;
    sign * match exp {
        0 => frac * 2f32.powi(-14),
        31 => if frac == 0. { f32::INFINITY } else { f32::NAN },
        _ => (1. + frac) * 2f32.powi(exp - 15),
    }
}
