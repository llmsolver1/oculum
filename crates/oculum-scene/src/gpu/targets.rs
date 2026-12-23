//! Textures that depend on the picture size. Kept until the size or quality changes.
use super::pipelines::{CONTACT, DEPTH, HDR, IDS, NORMAL, Pipelines};
use super::stock::{Stock, linear};
use super::Quality;
use super::job::{Resting, ShadowKey};
use std::cell::{Cell, OnceCell, RefCell};
use wgpu::*;

pub const BLOOM: usize = 4;
pub const ID_WIDTH: u32 = 160;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Shape {
    /// Render size; the output may be larger.
    pub size: [u32; 2],
    pub output: [u32; 2],
    pub ids: [u32; 2],
    pub samples: u32,
    pub scatter: bool,
    pub shadow: u32,
}
impl Shape {
    pub fn new(output: [u32; 2], quality: &Quality) -> Shape {
        let scaled = |v: u32| ((v as f32 * quality.scale).round() as u32).max(1);
        let ids = [ID_WIDTH, (ID_WIDTH * output[1]).div_ceil(output[0]).clamp(1, 640)];
        Shape {
            size: output.map(scaled),
            output,
            ids,
            samples: quality.samples,
            scatter: quality.counts.scatter,
            shadow: quality.shadow,
        }
    }
}

pub struct Targets {
    pub shape: Shape,
    /// Multisampled colour, received light and depth.
    pub color_ms: Option<TextureView>,
    pub soft_ms: Option<TextureView>,
    pub depth: TextureView,
    pub color: TextureView,
    pub soft: TextureView,
    pub shadow: TextureView,
    shadow_map: Texture,
    /// The same for the parts that rest, and what it holds. Made when a lamp stays in place.
    resting: OnceCell<(Texture, TextureView)>,
    pub resting_key: RefCell<Option<Resting>>,
    /// The casters of the last picture.
    pub casters: RefCell<Vec<(u32, u64)>>,
    /// Number of the job whose picture is still here whole, or 0.
    pub holds: Cell<u64>,
    /// What the shadow map holds, so a still scene does not draw it again.
    pub shadow_key: RefCell<Option<ShadowKey>>,
    pub half_depth: TextureView,
    pub half_normal: TextureView,
    pub contact: [TextureView; 2],
    pub soft_half: [TextureView; 2],
    /// Shrinking sizes, then the same sizes growing back.
    pub bloom: Vec<TextureView>,
    pub bloom_up: Vec<TextureView>,
    pub ids: Texture,
    pub ids_view: TextureView,
    pub ids_depth: TextureView,
    pub lit: BindGroup,
    pub occlusion: BindGroup,
    pub occlusion_blur: BindGroup,
    pub soften: [BindGroup; 2],
    pub shrink: Vec<BindGroup>,
    pub grow: Vec<BindGroup>,
    pub finish: BindGroup,
    blank: TextureView,
    clamp: Sampler,
}

fn tex(binding: u32, view: &TextureView) -> BindGroupEntry<'_> {
    BindGroupEntry { binding, resource: BindingResource::TextureView(view) }
}
fn smp(binding: u32, sampler: &Sampler) -> BindGroupEntry<'_> {
    BindGroupEntry { binding, resource: BindingResource::Sampler(sampler) }
}

fn post_group(dev: &Device, pipes: &Pipelines, images: [&TextureView; 4], depth: &TextureView, clamp: &Sampler) -> BindGroup {
    dev.create_bind_group(&BindGroupDescriptor {
        label: Some("post"),
        layout: &pipes.layouts.post,
        entries: &[
            tex(0, images[0]),
            tex(1, images[1]),
            tex(2, images[2]),
            tex(3, images[3]),
            tex(4, depth),
            smp(5, clamp),
        ],
    })
}

impl Targets {
    pub fn resting(&self, dev: &Device) -> &(Texture, TextureView) {
        self.resting.get_or_init(|| {
            let texture = dev.create_texture(&TextureDescriptor {
                label: Some("resting shadow"),
                size: self.shadow_map.size(),
                mip_level_count: 1,
                sample_count: 1,
                dimension: TextureDimension::D2,
                format: DEPTH,
                usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::COPY_SRC,
                view_formats: &[],
            });
            let view = texture.create_view(&Default::default());
            (texture, view)
        })
    }
    pub fn copy_resting(&self, dev: &Device, encoder: &mut CommandEncoder) {
        encoder.copy_texture_to_texture(self.resting(dev).0.as_image_copy(), self.shadow_map.as_image_copy(), self.shadow_map.size());
    }
    /// Inputs of the last pass when it shows a running average.
    pub fn finish_average(&self, dev: &Device, pipes: &Pipelines, average: &TextureView) -> BindGroup {
        let b = &self.blank;
        post_group(dev, pipes, [average, b, b, &self.bloom_up[0]], &self.half_depth, &self.clamp)
    }
    pub fn new(dev: &Device, pipes: &Pipelines, stock: &Stock, shape: Shape) -> Targets {
        let make = |label, [w, h]: [u32; 2], samples, format, extra: TextureUsages| {
            let usage = TextureUsages::RENDER_ATTACHMENT
                | if samples == 1 { TextureUsages::TEXTURE_BINDING } else { TextureUsages::empty() };
            dev.create_texture(&TextureDescriptor {
                label: Some(label),
                size: Extent3d { width: w.max(1), height: h.max(1), depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: samples,
                dimension: TextureDimension::D2,
                format,
                usage: usage | extra,
                view_formats: &[],
            })
        };
        let none = TextureUsages::empty();
        let view = |label, size, samples, format| make(label, size, samples, format, none).create_view(&Default::default());
        let (size, n) = (shape.size, shape.samples);
        let half = size.map(|v| v.div_ceil(2));
        let one = [1, 1];
        let when = |on: bool, size| if on { size } else { one };
        let color = view("color", size, 1, HDR);
        let soft = view("received light", when(shape.scatter, size), 1, HDR);
        let shadow_map = make("shadow", [shape.shadow; 2], 1, DEPTH, TextureUsages::COPY_DST);
        let shadow = shadow_map.create_view(&Default::default());
        let half_depth = view("half depth", half, 1, DEPTH);
        let half_normal = view("half normal", half, 1, NORMAL);
        let contact = ["contact a", "contact b"].map(|l| view(l, half, 1, CONTACT));
        let soft_half = ["soft a", "soft b"].map(|l| view(l, when(shape.scatter, half), 1, HDR));
        let bloom_size: Vec<[u32; 2]> =
            (0..BLOOM).map(|i| half.map(|v| (v >> (i + 1)).max(1))).collect();
        let bloom: Vec<_> = bloom_size.iter().map(|&s| view("bloom", s, 1, HDR)).collect();
        let bloom_up: Vec<_> = bloom_size[..BLOOM - 1].iter().map(|&s| view("bloom up", s, 1, HDR)).collect();
        let ids = make("ids", shape.ids, 1, IDS, TextureUsages::COPY_SRC);
        let blank = view("blank", one, 1, HDR);
        let clamp = dev.create_sampler(&linear(AddressMode::ClampToEdge));
        let wrap = dev.create_sampler(&SamplerDescriptor {
            mipmap_filter: MipmapFilterMode::Nearest,
            ..linear(AddressMode::Repeat)
        });
        let test = dev.create_sampler(&SamplerDescriptor {
            label: Some("shadow"),
            compare: Some(CompareFunction::LessEqual),
            mipmap_filter: MipmapFilterMode::Nearest,
            ..linear(AddressMode::ClampToEdge)
        });
        let lit = dev.create_bind_group(&BindGroupDescriptor {
            label: Some("lit"),
            layout: &pipes.layouts.lit,
            entries: &[
                tex(0, &stock.volumes[0]),
                tex(1, &stock.volumes[1]),
                tex(2, &stock.volumes[2]),
                smp(3, &wrap),
                tex(4, &stock.studio),
                tex(5, &stock.glow),
                smp(6, &clamp),
                tex(7, &shadow),
                smp(8, &test),
                tex(9, &contact[1]),
                tex(10, &half_depth),
            ],
        });
        let post = |images| post_group(dev, pipes, images, &half_depth, &clamp);
        let b = &blank;
        // Each size reads the one above; growing back starts from the smallest.
        let shrink = (0..BLOOM).map(|i| post([if i == 0 { &color } else { &bloom[i - 1] }, b, b, b])).collect();
        let grow = (0..BLOOM - 1)
            .map(|i| post([&bloom[i], if i == BLOOM - 2 { &bloom[i + 1] } else { &bloom_up[i + 1] }, b, b]))
            .collect();
        Targets {
            lit,
            occlusion: post([&half_normal, b, b, b]),
            occlusion_blur: post([&contact[0], b, b, b]),
            soften: [post([&soft, &color, b, b]), post([&soft_half[0], &color, b, b])],
            shrink,
            grow,
            finish: post([&color, &soft, &soft_half[1], &bloom_up[0]]),
            color_ms: (n > 1).then(|| view("color ms", size, n, HDR)),
            soft_ms: (n > 1 && shape.scatter).then(|| view("received light ms", size, n, HDR)),
            depth: view("depth", size, n, DEPTH),
            ids_view: ids.create_view(&Default::default()),
            ids_depth: view("ids depth", shape.ids, 1, DEPTH),
            shape,
            color,
            soft,
            shadow,
            shadow_key: Default::default(),
            shadow_map,
            resting: OnceCell::new(),
            resting_key: Default::default(),
            casters: Default::default(),
            holds: Default::default(),
            blank,
            clamp,
            half_depth,
            half_normal,
            contact,
            soft_half,
            bloom,
            bloom_up,
            ids,
        }
    }
}
