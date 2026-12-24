//! Draws ribbons with the shaders of the atlas on a native device and measures their edges:
//! `oculum-preview edges [OUT.png]`. The app builds the same pipelines in `body/gpu.rs`.
#[path = "../../oculum/src/body/atlas_shader.rs"]
mod atlas;
use atlas::{EDGE_SAMPLES, variant};
use wgpu::{util::DeviceExt, *};

const MODEL: &str = concat!(include_str!("../../oculum/src/body/legibility.wgsl"), "\n", include_str!("../../oculum/src/body/model.wgsl"));
/// Structures in the table, and the one that is drawn.
const PARTS: usize = 16;
const PART: u32 = 5;

/// A flat ribbon that faces the camera, or a tube of six sides: its middle and half its length in pixels, its width, its angle.
#[derive(Clone, Copy)]
pub struct Ribbon {
    pub at: [f32; 2],
    pub half: f32,
    pub width: f32,
    pub angle: f32,
    pub tube: bool,
}
pub struct Picture {
    pub rgba: Vec<u8>,
    /// The structure that a tap on each pixel finds.
    #[allow(dead_code)]
    pub ids: Vec<u32>,
}

pub struct Lab {
    dev: Device,
    queue: Queue,
    edges: bool,
    geometry: RenderPipeline,
    lighting: RenderPipeline,
    present: RenderPipeline,
}
impl Lab {
    pub fn new(dev: &Device, queue: &Queue, edges: bool) -> Self {
        let module = dev.create_shader_module(ShaderModuleDescriptor { label: None, source: ShaderSource::Wgsl(variant(MODEL, edges).into()) });
        let make = |entry: &str, targets: &[TextureFormat]| {
            let mesh = entry == "geometry";
            let (point, surface) = (vertex_attr_array![0=>Float32x3,1=>Snorm16x4,2=>Uint32], vertex_attr_array![3=>Unorm8x4]);
            let buffers = [
                Some(VertexBufferLayout { array_stride: 24, step_mode: VertexStepMode::Vertex, attributes: &point }),
                Some(VertexBufferLayout { array_stride: 4, step_mode: VertexStepMode::Instance, attributes: &surface }),
            ];
            let targets: Vec<_> = targets.iter().map(|f| Some((*f).into())).collect();
            dev.create_render_pipeline(&RenderPipelineDescriptor {
                label: Some(entry),
                layout: None,
                cache: None,
                multiview_mask: None,
                vertex: VertexState {
                    module: &module,
                    entry_point: Some(if mesh { "model" } else { "screen" }),
                    compilation_options: Default::default(),
                    buffers: if mesh { &buffers } else { &[] },
                },
                primitive: Default::default(),
                multisample: MultisampleState { count: if mesh && edges { EDGE_SAMPLES } else { 1 }, ..Default::default() },
                depth_stencil: mesh.then_some(DepthStencilState {
                    format: TextureFormat::Depth32Float,
                    depth_write_enabled: Some(true),
                    depth_compare: Some(CompareFunction::Less),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                fragment: Some(FragmentState { module: &module, entry_point: Some(entry), compilation_options: Default::default(), targets: &targets }),
            })
        };
        use TextureFormat::*;
        Self {
            dev: dev.clone(),
            queue: queue.clone(),
            edges,
            geometry: make("geometry", &[Rgba8Unorm, R16Uint, Rgba8Unorm]),
            lighting: make("studio", &[Rgba8Unorm]),
            present: make("present", &[Rgba8Unorm, R32Uint]),
        }
    }
    /// `scale`: shaded pixels along each side of one of the picture. `growth`: of thin structures. The
    /// view is 25.6 cm high whatever the size, so that the backdrop is the same.
    pub fn draw(&self, [w, h]: [u32; 2], scale: u32, growth: f32, ribbons: &[Ribbon]) -> Picture {
        let dev = &self.dev;
        let (iw, ih) = (w * scale, h * scale);
        let half = 0.128f32;
        let pixel = half * 2. / h as f32;
        let mut camera = [0f32; 36];
        (camera[3], camera[6]) = (half, w as f32 / h as f32);
        camera[24..28].copy_from_slice(&[iw as f32, ih as f32, h as f32, growth]);
        let mut parts = vec![0u32; PARTS * 3];
        for i in 1..PARTS {
            (parts[i], parts[PARTS + i]) = (0xe0e0e0, 1f32.to_bits());
        }
        if let Some(tube) = ribbons.iter().find(|r| r.tube) {
            // As `Studio::measure` in the app notes it.
            parts[PARTS * 2 + PART as usize] = ((tube.width * pixel / 2e-5).round() as u32) << 12;
        }
        let mut vertices: Vec<u8> = vec![];
        let mut indices: Vec<u32> = vec![];
        for r in ribbons {
            let (s, c) = r.angle.sin_cos();
            let first = vertices.len() as u32 / 24;
            if r.tube {
                for k in 0..12 {
                    let (z, q) = ((k / 2) as f32 * std::f32::consts::TAU / 6.).sin_cos();
                    let (l, wide) = (if k % 2 == 0 { -r.half } else { r.half }, r.width * 0.5);
                    let at = [r.at[0] - w as f32 * 0.5 + c * l - s * q * wide, h as f32 * 0.5 - r.at[1] + s * l + c * q * wide, z * wide];
                    at.iter().for_each(|v| vertices.extend((v * pixel).to_le_bytes()));
                    [-s * q, c * q, z, 0.].iter().for_each(|v| vertices.extend(((v * 32_767.) as i16).to_le_bytes()));
                    vertices.extend(PART.to_le_bytes());
                }
                indices.extend((0..6u32).flat_map(|k| { let (a, b) = (k * 2, (k + 1) % 6 * 2); [a, a + 1, b, b, a + 1, b + 1] }).map(|i| first + i));
                continue;
            }
            for [along, across] in [[-1f32, -1f32], [1., -1.], [1., 1.], [-1., 1.]] {
                let (l, q) = (along * r.half, across * r.width * 0.5);
                let at = [r.at[0] - w as f32 * 0.5 + c * l - s * q, h as f32 * 0.5 - r.at[1] + s * l + c * q];
                [at[0] * pixel, at[1] * pixel, 0.].iter().for_each(|v| vertices.extend(v.to_le_bytes()));
                [0i16, 0, 32767, 0].iter().for_each(|v| vertices.extend(v.to_le_bytes()));
                vertices.extend(PART.to_le_bytes());
            }
            indices.extend([0, 1, 2, 0, 2, 3].map(|i| first + i));
        }
        let count = indices.len() as u32;
        let buffer = |contents: &[u8], usage| dev.create_buffer_init(&util::BufferInitDescriptor { label: None, contents, usage });
        let floats = |v: &[f32]| v.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>();
        let words = |v: &[u32]| v.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>();
        let camera = buffer(&floats(&camera), BufferUsages::UNIFORM);
        let finish = buffer(&floats(&[w as f32, h as f32, 0., 0., 0., 0., 0., 0., 0., 0., 0., 0.]), BufferUsages::UNIFORM);
        let table = buffer(&words(&parts), BufferUsages::STORAGE);
        let nothing = buffer(&[0; 4096], BufferUsages::STORAGE);
        let (vertices, indices) = (buffer(&vertices, BufferUsages::VERTEX), buffer(&words(&indices), BufferUsages::INDEX));
        let neutral = buffer(&[255, 0, 0, 0], BufferUsages::VERTEX);
        let texture = |format, [width, height]: [u32; 2], sample_count, extra| {
            dev.create_texture(&TextureDescriptor {
                label: None,
                size: Extent3d { width, height, depth_or_array_layers: 1 },
                format,
                dimension: TextureDimension::D2,
                mip_level_count: 1,
                sample_count,
                usage: TextureUsages::RENDER_ATTACHMENT | extra,
                view_formats: &[],
            })
        };
        let (inner, read, samples) = ([iw, ih], TextureUsages::TEXTURE_BINDING, if self.edges { EDGE_SAMPLES } else { 1 });
        use TextureFormat::*;
        let made = [(Rgba8Unorm, samples), (R16Uint, samples), (Rgba8Unorm, samples), (Depth32Float, samples), (Rg8Unorm, 1), (Rgba8Unorm, 1)].map(|(format, n)| texture(format, inner, n, read));
        let [normal, ids, surface, depth, contacts, lit] = std::array::from_fn(|i| made[i].create_view(&Default::default()));
        let out = [Rgba8Unorm, R32Uint].map(|format| texture(format, [w, h], 1, TextureUsages::COPY_SRC));
        let [color, found] = std::array::from_fn(|i| out[i].create_view(&Default::default()));
        let entry = |binding, resource| BindGroupEntry { binding, resource };
        let view = |v| BindingResource::TextureView(v);
        let group = |pipe: &RenderPipeline, entries: &[BindGroupEntry]| dev.create_bind_group(&BindGroupDescriptor { label: None, layout: &pipe.get_bind_group_layout(0), entries });
        let groups = [
            group(&self.geometry, &[entry(0, camera.as_entire_binding()), entry(1, table.as_entire_binding()), entry(5, nothing.as_entire_binding())]),
            group(&self.lighting, &[
                entry(0, camera.as_entire_binding()), entry(1, table.as_entire_binding()), entry(2, view(&normal)), entry(3, view(&ids)), entry(4, view(&depth)),
                entry(6, view(&contacts)), entry(10, view(&surface)), entry(11, nothing.as_entire_binding()),
            ]),
            group(&self.present, &[entry(0, camera.as_entire_binding()), entry(1, table.as_entire_binding()), entry(3, view(&ids)), entry(7, view(&lit)), entry(9, finish.as_entire_binding())]),
        ];
        let mut enc = dev.create_command_encoder(&Default::default());
        let clear = |view, color| Some(RenderPassColorAttachment { view, depth_slice: None, resolve_target: None, ops: Operations { load: LoadOp::Clear(color), store: StoreOp::Store } });
        {
            let targets = [&normal, &ids, &surface].map(|v| clear(v, Color::TRANSPARENT));
            let mut pass = enc.begin_render_pass(&RenderPassDescriptor {
                color_attachments: &targets,
                depth_stencil_attachment: Some(RenderPassDepthStencilAttachment { view: &depth, depth_ops: Some(Operations { load: LoadOp::Clear(1.), store: StoreOp::Store }), stencil_ops: None }),
                ..Default::default()
            });
            pass.set_pipeline(&self.geometry);
            pass.set_bind_group(0, &groups[0], &[]);
            pass.set_vertex_buffer(0, vertices.slice(..));
            pass.set_vertex_buffer(1, neutral.slice(..));
            pass.set_index_buffer(indices.slice(..), IndexFormat::Uint32);
            pass.draw_indexed(0..count, 0, 0..1);
        }
        // Nothing near throws a shadow.
        drop(enc.begin_render_pass(&RenderPassDescriptor { color_attachments: &[clear(&contacts, Color::WHITE)], ..Default::default() }));
        for (pipe, group, targets) in [(&self.lighting, &groups[1], vec![clear(&lit, Color::TRANSPARENT)]), (&self.present, &groups[2], vec![clear(&color, Color::TRANSPARENT), clear(&found, Color::TRANSPARENT)])] {
            let mut pass = enc.begin_render_pass(&RenderPassDescriptor { color_attachments: &targets, ..Default::default() });
            pass.set_pipeline(pipe);
            pass.set_bind_group(0, group, &[]);
            pass.draw(0..3, 0..1);
        }
        let row = (w * 4).next_multiple_of(256);
        let copies = out.each_ref().map(|texture| {
            let copy = dev.create_buffer(&BufferDescriptor { label: None, size: u64::from(row * h), usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ, mapped_at_creation: false });
            enc.copy_texture_to_buffer(
                texture.as_image_copy(),
                TexelCopyBufferInfo { buffer: &copy, layout: TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: None } },
                Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            );
            copy
        });
        self.queue.submit([enc.finish()]);
        let [rgba, ids] = copies.map(|copy| {
            copy.slice(..).map_async(MapMode::Read, |r| r.expect("mapped"));
            dev.poll(PollType::wait_indefinitely()).expect("the device works");
            let bytes = copy.slice(..).get_mapped_range().expect("mapped").to_vec();
            bytes.chunks(row as usize).flat_map(|line| line[..w as usize * 4].to_vec()).collect::<Vec<u8>>()
        });
        Picture { rgba, ids: ids.as_chunks::<4>().0.iter().map(|b| u32::from_le_bytes(*b)).collect() }
    }
}
fn linear(rgba: &[u8]) -> Vec<f32> {
    rgba.as_chunks::<4>().0.iter().map(|p| (f32::from(p[1]) / 255.).powf(2.2)).collect()
}

/// Wide ribbons at many angles: how far each pixel is from the same picture with 16 samples, as a share
/// of the ribbon's brightness. Without samples, and with four.
pub fn outline(dev: &Device, queue: &Queue) -> [[f32; 2]; 2] {
    let size = [256, 256];
    [false, true].map(|edges| {
        let (lab, plain) = (Lab::new(dev, queue, edges), Lab::new(dev, queue, false));
        let (mut worst, mut sum, mut count) = (0f32, 0f32, 0);
        for i in 0..12 {
            let ribbon = [Ribbon { at: [128.3, 127.6], half: 90., width: 41.3, angle: i as f32 * 0.2618 + 0.05, tube: false }];
            // The same view with 4 x 4 shaded pixels for each, averaged here in linear light.
            let fine = linear(&plain.draw(size.map(|v| v * 4), 1, 0., &ribbon.map(|r| Ribbon { at: r.at.map(|v| v * 4.), half: r.half * 4., width: r.width * 4., ..r })).rgba);
            let ours = linear(&lab.draw(size, 1, 0., &ribbon).rgba);
            let (full, w) = (ours[128 * 256 + 128], size[0] as usize);
            for (at, value) in ours.iter().enumerate() {
                let (x, y) = (at % w, at / w);
                let sixteen = (0..16).map(|k| fine[(y * 4 + k / 4) * w * 4 + x * 4 + k % 4]).sum::<f32>() / 16.;
                let off = (value - sixteen).abs() / full;
                // Edge pixels only: the backdrop is a gradient, not quite the same at another size.
                let covered = (0..16).filter(|k| fine[(y * 4 + k / 4) * w * 4 + x * 4 + k % 4] > full * 0.5).count();
                if (1..16).contains(&covered) {
                    (worst, sum, count) = (worst.max(off), sum + off, count + 1);
                }
            }
        }
        [worst, sum / count.max(1) as f32]
    })
}
/// A tube at one angle: the brightness across it at each step along it, as a share of a wide tube's for
/// each pixel of width, the least and the mean; and the share of its middle line that a tap finds.
fn line(lab: &Lab, width: f32, angle: f32) -> [f32; 3] {
    const N: usize = 256;
    let tube = |width| [Ribbon { at: [128.37, 127.61], half: 100., width, angle, tube: true }];
    let full = linear(&lab.draw([N as u32; 2], 1, 0.3, &tube(40.)).rgba)[127 * N + 128];
    let picture = lab.draw([N as u32; 2], 1, 0.3, &tube(width));
    let empty = linear(&lab.draw([N as u32; 2], 1, 0.3, &[Ribbon { at: [-900., -900.], half: 1., width: 1., angle: 0., tube: false }]).rgba);
    let light: Vec<f32> = linear(&picture.rgba).iter().zip(&empty).map(|(a, b)| (a - b).max(0.)).collect();
    let (s, c) = angle.sin_cos();
    let (mut least, mut sum, mut found) = (f32::MAX, 0., 0);
    const STEPS: usize = 160;
    for i in 0..STEPS {
        let l = i as f32 - STEPS as f32 * 0.5;
        let at = |q: f32| [128.37 + c * l + s * q, 127.61 - s * l + c * q];
        // All light within two pixels of the line and half a pixel along it.
        let mut across = 0.;
        for k in -8..=8 {
            let p = at(k as f32 * 0.25);
            let [x, y] = p.map(|v| v - 0.5);
            let (fx, fy) = (x - x.floor(), y - y.floor());
            let pixel = |dx: usize, dy: usize| light[(y as usize + dy) * N + x as usize + dx];
            across += 0.25 * ((pixel(0, 0) * (1. - fx) + pixel(1, 0) * fx) * (1. - fy) + (pixel(0, 1) * (1. - fx) + pixel(1, 1) * fx) * fy);
        }
        let [x, y] = at(0.).map(|v| v as usize);
        found += usize::from(picture.ids[y * N + x] == PART);
        least = least.min(across / full);
        sum += across / full;
    }
    [least, sum / STEPS as f32, found as f32 / STEPS as f32]
}
/// Thin tubes at many angles: none may break, their light has to follow their width, a tap finds them.
fn lines(dev: &Device, queue: &Queue) -> Result<(), String> {
    let mut wrong = vec![];
    for edges in [false, true] {
        let lab = Lab::new(dev, queue, edges);
        for width in [0.3f32, 0.5, 0.7, 1.] {
            let all: Vec<[f32; 3]> = (0..13).map(|i| line(&lab, width, i as f32 * 0.1309 + 0.013)).collect();
            let least = all.iter().map(|l| l[0] / l[1]).fold(f32::MAX, f32::min);
            let (low, high) = all.iter().fold((f32::MAX, 0f32), |(a, b), l| (a.min(l[1]), b.max(l[1])));
            let found = all.iter().map(|l| l[2]).fold(1., f32::min);
            println!("{} a tube of {width} pixels: light as of {low:.2} to {high:.2} pixels, its darkest place has {:.0} % of the mean, a tap finds {:.0} %", if edges { "four samples," } else { "one sample,  " }, least * 100., found * 100.);
            if edges && (least < 0.6 || low < width * 0.7 || high > width * 1.35 || found < 0.99) {
                wrong.push(format!("{width} pixels"));
            }
        }
    }
    if wrong.is_empty() { Ok(()) } else { Err(format!("thin tubes are wrong: {}", wrong.join(", "))) }
}
pub fn run() -> Result<(), String> {
    let studio = super::draw::Studio::new();
    let thin = lines(&studio.dev, &studio.queue);
    let [plain, edges] = outline(&studio.dev, &studio.queue);
    println!("outline against 16 samples, share of the brightness: one sample at most {:.2}, {:.3} on average; {EDGE_SAMPLES} samples at most {:.2}, {:.3}", plain[0], plain[1], edges[0], edges[1]);
    // Four samples know coverage in quarters. The worst pixels are the corners.
    if edges[0] > 0.5 || edges[1] > 0.11 || edges[1] > plain[1] * 0.4 {
        return Err("the edges are too far from 16 samples".into());
    }
    thin
}
