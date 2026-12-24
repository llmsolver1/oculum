//! Textures that never change: noise volumes and the blurred studio. Made in small pieces.
use super::noise::{self, LEVELS, SIZE, VOLUMES};
use super::pipelines::{HDR, Key, Pipelines, Studio};
use super::shaders::STUDIO_LEVELS;
use wgpu::*;

const SOURCE: u32 = 256;
const GLOW: u32 = 16;
const STRIDE: u64 = 256;

struct Pass {
    kind: Studio,
    target: TextureView,
    source: Option<BindGroup>,
    slot: u32,
}
pub struct Stock {
    pub volumes: Vec<TextureView>,
    pub studio: TextureView,
    pub glow: TextureView,
    textures: Vec<Texture>,
    /// Next slice of each volume in turn, then mip levels.
    slice: usize,
    bytes: Vec<u8>,
    /// The volumes are made somewhere else, and whether they are here.
    elsewhere: bool,
    given: Vec<u8>,
    passes: Vec<Pass>,
    next: usize,
}

pub const STUDIO_KEYS: [Key; 4] =
    [Key::Studio(Studio::Draw), Key::Studio(Studio::Halve), Key::Studio(Studio::Blur), Key::Studio(Studio::Receive)];

impl Stock {
    pub fn new(dev: &Device, queue: &Queue, pipes: &Pipelines) -> Self {
        let textures: Vec<Texture> = VOLUMES
            .iter()
            .map(|v| {
                dev.create_texture(&TextureDescriptor {
                    label: Some(&format!("noise {v:?}")),
                    size: Extent3d { width: SIZE as u32, height: SIZE as u32, depth_or_array_layers: SIZE as u32 },
                    mip_level_count: LEVELS,
                    sample_count: 1,
                    dimension: TextureDimension::D3,
                    format: TextureFormat::Rgba8Unorm,
                    usage: TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
                    view_formats: &[],
                })
            })
            .collect();
        let cube = |label, size: u32, levels| {
            dev.create_texture(&TextureDescriptor {
                label: Some(label),
                size: Extent3d { width: size, height: size, depth_or_array_layers: 6 },
                mip_level_count: levels,
                sample_count: 1,
                dimension: TextureDimension::D2,
                format: HDR,
                usage: TextureUsages::TEXTURE_BINDING | TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            })
        };
        let levels = STUDIO_LEVELS + 1;
        let (source, studio, glow) =
            (cube("studio source", SOURCE, levels), cube("studio", SOURCE, levels), cube("glow", GLOW, 1));
        let whole = |t: &Texture, base: u32, count: Option<u32>| {
            t.create_view(&TextureViewDescriptor {
                dimension: Some(TextureViewDimension::Cube),
                base_mip_level: base,
                mip_level_count: count,
                ..Default::default()
            })
        };
        let face = |t: &Texture, side: u32, level: u32| {
            t.create_view(&TextureViewDescriptor {
                dimension: Some(TextureViewDimension::D2),
                base_array_layer: side,
                array_layer_count: Some(1),
                base_mip_level: level,
                mip_level_count: Some(1),
                ..Default::default()
            })
        };
        // (side, roughness, size of the source) for each pass.
        let mut table: Vec<[f32; 4]> = vec![];
        let sampler = dev.create_sampler(&linear(AddressMode::ClampToEdge));
        let slots = 6 * (1 + 2 * levels as u64);
        let buffer = dev.create_buffer(&BufferDescriptor {
            label: Some("studio passes"),
            size: STRIDE * slots,
            usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let read = |view: &TextureView| {
            dev.create_bind_group(&BindGroupDescriptor {
                label: Some("studio"),
                layout: &pipes.layouts.studio,
                entries: &[
                    BindGroupEntry {
                        binding: 0,
                        resource: BindingResource::Buffer(BufferBinding {
                            buffer: &buffer,
                            offset: 0,
                            size: BufferSize::new(16),
                        }),
                    },
                    BindGroupEntry { binding: 1, resource: BindingResource::TextureView(view) },
                    BindGroupEntry { binding: 2, resource: BindingResource::Sampler(&sampler) },
                ],
            })
        };
        let mut passes = vec![];
        let mut add = |kind, target: &Texture, level: u32, source: &BindGroup, rough: f32| {
            for side in 0..6 {
                passes.push(Pass {
                    kind,
                    target: face(target, side, level),
                    source: Some(source.clone()),
                    slot: table.len() as u32,
                });
                table.push([side as f32, rough, SOURCE as f32, 0.]);
            }
        };
        // The first pass reads nothing; the finished glow cube stands in for the binding.
        let unused = read(&whole(&glow, 0, Some(1)));
        add(Studio::Draw, &source, 0, &unused, 0.);
        for level in 1..levels {
            add(Studio::Halve, &source, level, &read(&whole(&source, level - 1, Some(1))), 0.);
        }
        let all = read(&whole(&source, 0, None));
        add(Studio::Draw, &studio, 0, &unused, 0.);
        for level in 1..levels {
            add(Studio::Blur, &studio, level, &all, level as f32 / STUDIO_LEVELS as f32);
        }
        add(Studio::Receive, &glow, 0, &all, 0.);
        let mut raw = vec![0u8; (STRIDE * table.len() as u64) as usize];
        for (i, row) in table.iter().enumerate() {
            raw[i * STRIDE as usize..][..16].copy_from_slice(bytemuck::bytes_of(row));
        }
        queue.write_buffer(&buffer, 0, &raw);
        pipes.want(dev, &STUDIO_KEYS);
        Stock {
            volumes: textures.iter().map(|t| t.create_view(&Default::default())).collect(),
            studio: whole(&studio, 0, None),
            glow: whole(&glow, 0, None),
            textures,
            slice: 0,
            bytes: vec![],
            elsewhere: false,
            given: vec![],
            passes,
            next: 0,
        }
    }
    /// Finished and total pieces.
    pub fn progress(&self) -> (usize, usize) {
        (self.slice + self.next, VOLUMES.len() * SIZE + self.passes.len())
    }
    pub fn ready(&self) -> bool {
        self.progress().0 == self.progress().1
    }
    /// Does one small piece of work.
    pub fn poll(&mut self, dev: &Device, queue: &Queue, pipes: &Pipelines) {
        if self.next < self.passes.len() && pipes.want(dev, &STUDIO_KEYS) {
            let mut encoder = dev.create_command_encoder(&Default::default());
            for pass in self.passes[self.next..].iter().take(6) {
                let mut p = encoder.begin_render_pass(&RenderPassDescriptor {
                    label: Some("studio"),
                    color_attachments: &[Some(RenderPassColorAttachment {
                        view: &pass.target,
                        depth_slice: None,
                        resolve_target: None,
                        ops: Operations { load: LoadOp::Clear(Color::BLACK), store: StoreOp::Store },
                    })],
                    ..Default::default()
                });
                p.set_pipeline(&pipes.get(Key::Studio(pass.kind)).expect("wanted above"));
                p.set_bind_group(0, pass.source.as_ref(), &[pass.slot * STRIDE as u32]);
                p.draw(0..3, 0..1);
            }
            queue.submit([encoder.finish()]);
            self.next = (self.next + 6).min(self.passes.len());
        }
        for _ in 0..4 {
            self.noise(queue);
        }
    }
    /// The noise is computed on another thread and comes with [`Self::give`].
    pub fn wait_for_noise(&mut self) {
        self.elsewhere = true;
    }
    pub fn needs_noise(&self) -> bool {
        self.given.is_empty() && self.slice < VOLUMES.len() * SIZE
    }
    /// All volumes with all their levels, from [`volumes`].
    pub fn give(&mut self, bytes: Vec<u8>) {
        if bytes.len() == VOLUMES.len() * volume_bytes() {
            (self.given, self.slice) = (bytes, 0);
        } else {
            self.elsewhere = false;
        }
    }
    fn noise(&mut self, queue: &Queue) {
        if self.slice >= VOLUMES.len() * SIZE || self.elsewhere && self.given.is_empty() {
            return;
        }
        let (volume, z) = (self.slice / SIZE, self.slice % SIZE);
        self.slice += 1;
        if !self.given.is_empty() {
            let whole = &self.given[volume * volume_bytes()..][..volume_bytes()];
            let plane = SIZE * SIZE * 4;
            self.write(queue, volume, 0, z as u32, 1, &whole[z * plane..][..plane]);
            if z + 1 == SIZE {
                let mut at = SIZE * plane;
                for level in 1..LEVELS {
                    let n = SIZE >> level;
                    self.write(queue, volume, level, 0, n as u32, &whole[at..][..n * n * n * 4]);
                    at += n * n * n * 4;
                }
            }
            if self.slice == VOLUMES.len() * SIZE {
                self.given = vec![];
            }
            return;
        }
        self.bytes.extend(noise::slice(VOLUMES[volume], z));
        if z + 1 == SIZE {
            let mut data = std::mem::take(&mut self.bytes);
            for level in 0..LEVELS {
                let n = SIZE >> level;
                self.write(queue, volume, level, 0, n as u32, &data);
                data = noise::halve(&data, n);
            }
        }
    }
    fn write(&self, queue: &Queue, volume: usize, level: u32, z: u32, layers: u32, data: &[u8]) {
        let n = (SIZE >> level) as u32;
        queue.write_texture(
            TexelCopyTextureInfo {
                texture: &self.textures[volume],
                mip_level: level,
                origin: Origin3d { x: 0, y: 0, z },
                aspect: TextureAspect::All,
            },
            data,
            TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(n * 4), rows_per_image: Some(n) },
            Extent3d { width: n, height: n, depth_or_array_layers: layers },
        );
    }
}
fn volume_bytes() -> usize {
    (0..LEVELS).map(|l| (SIZE >> l).pow(3) * 4).sum()
}
/// The noise of [`Stock`], computed at once: for a thread that draws nothing.
pub fn volumes() -> Vec<u8> {
    let mut out = Vec::with_capacity(VOLUMES.len() * volume_bytes());
    for volume in VOLUMES {
        let mut data: Vec<u8> = (0..SIZE).flat_map(|z| noise::slice(volume, z)).collect();
        for level in 0..LEVELS {
            out.extend(&data);
            data = noise::halve(&data, SIZE >> level);
        }
    }
    out
}
pub fn linear(edge: AddressMode) -> SamplerDescriptor<'static> {
    SamplerDescriptor {
        label: Some("linear"),
        address_mode_u: edge,
        address_mode_v: edge,
        address_mode_w: edge,
        mag_filter: FilterMode::Linear,
        min_filter: FilterMode::Linear,
        mipmap_filter: MipmapFilterMode::Linear,
        ..Default::default()
    }
}
