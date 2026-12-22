//! One picture as a list of bounded pieces of work.
use super::ids::IdMap;
use super::pipelines::{Key, Post, Studio};
use super::readback::{Readback, TimeRead};
use super::pose::{Bounds, dual_quats, fit_light, view_projection};
use super::targets::{BLOOM, Shape, Targets};
use super::upload::{FRAME_BYTES, MAX_CUTS, PART_BYTES, SceneGpu};
use super::{Core, Quality, View, ids};
use crate::format::Surface;
use crate::math::{V3, v3};
use crate::script::Frame;
use std::collections::VecDeque;
use std::ops::Range;
use std::rc::Rc;
use wgpu::*;

const OVERLAY: u32 = Surface::Overlay as u32;
/// A part this solid is drawn without blending.
const SOLID: f32 = 0.997;
const HIDDEN: f32 = 0.004;
/// Fainter parts throw no shadow and do not darken what is behind them. The passes for that can
/// only draw a part whole or in dots.
const FAINT: f32 = 0.5;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Progress {
    pub done: u32,
    pub total: u32,
    /// A newer job took over; this one will not finish.
    pub stopped: bool,
}
impl Progress {
    pub fn finished(&self) -> bool {
        self.done == self.total
    }
}

type Rect = [u32; 4];
#[derive(Clone, Debug)]
struct Draw {
    part: u32,
    kind: u32,
    material: u32,
    index: Range<u32>,
    vertex: i32,
    cut: bool,
    fading: bool,
    opacity: f32,
    /// See-through parts of one group show only their nearest surface.
    group: usize,
    /// Pixels the part may cover: x, y, width, height.
    rect: Rect,
    in_view: bool,
    in_light: bool,
    distance: f32,
}
#[derive(Clone, Debug)]
enum Work {
    Shadow { draws: Vec<Draw>, first: bool },
    Normals { draws: Vec<Draw>, first: bool },
    Screen { pass: Post, tile: Option<Rect>, first: bool },
    Bloom { shrink: bool, level: usize },
    Depth { draws: Vec<Draw>, first: bool },
    /// Shades a tile. `whole` also draws the depth, in the same pass.
    Main { tile: Rect, whole: bool, first: bool, last: bool },
    Ids,
}

pub struct Job {
    core: Rc<Core>,
    targets: Rc<Targets>,
    number: u64,
    side: usize,
    work: VecDeque<Work>,
    total: u32,
    sliced: bool,
    quality: Quality,
    solid: Vec<Draw>,
    ghosts: Vec<Draw>,
    /// Uniforms, written with the first step.
    writes: Vec<(Buffer, Vec<u8>)>,
    group: BindGroup,
    vertices: Buffer,
    indices: Buffer,
    ids: Option<IdRead>,
    /// Names of the passes recorded so far, for the clock.
    names: Vec<&'static str>,
    times: Option<TimeRead>,
}

/// Pipelines every picture needs.
fn common_keys(q: &Quality, gather: bool) -> Vec<Key> {
    let mut out = vec![
        Key::Shadow { holes: false },
        Key::Shadow { holes: true },
        Key::Normals { holes: false },
        Key::Normals { holes: true },
        Key::Ids,
        Key::Backdrop { samples: q.samples, soft: q.counts.scatter },
        Key::Studio(Studio::Draw),
    ];
    for cut in [false, true] {
        for colors in [0, 1 + q.counts.scatter as u32] {
            out.push(Key::Depth { cut, samples: q.samples, colors });
        }
    }
    let mut posts = vec![Post::Occlusion, Post::OcclusionBlur, Post::Present];
    if q.counts.scatter {
        posts.extend([Post::SoftenX, Post::SoftenY]);
    }
    if q.bloom {
        posts.extend([Post::ShrinkFirst, Post::Shrink, Post::Grow]);
    }
    if gather {
        posts.extend([Post::Gather, Post::PresentGathered]);
    }
    out.extend(posts.into_iter().map(|p| Key::Post(p, q.counts)));
    out
}
/// Every pipeline a scene with these surface kinds can need, the usual ones first.
pub fn keys(kinds: &[u32], q: &Quality) -> Vec<Key> {
    let mut kinds = kinds.to_vec();
    kinds.sort_unstable();
    kinds.dedup();
    let mut out = common_keys(q, false);
    for (cut, ghost) in [(false, false), (false, true), (true, false), (true, true)] {
        out.extend(kinds.iter().map(|&kind| surface(kind, cut, ghost, q)));
    }
    out.extend(common_keys(q, true));
    out
}
fn surface(kind: u32, cut: bool, ghost: bool, q: &Quality) -> Key {
    Key::Surface { kind, cut, ghost, samples: q.samples, counts: q.counts }
}

/// Bases 2 and 3 cover the pixel evenly at any count.
fn halton(mut i: u32, base: u32) -> f32 {
    let (mut f, mut r) = (1., 0.);
    while i > 0 {
        f /= base as f32;
        r += f * (i % base) as f32;
        i /= base;
    }
    r
}

/// Cuts draws into groups of at most `limit` triangles, splitting large parts.
fn batches(draws: &[Draw], limit: Option<u32>) -> Vec<Vec<Draw>> {
    let Some(limit) = limit.map(|l| l.max(100) * 3) else {
        return vec![draws.to_vec()];
    };
    let mut out = vec![vec![]];
    let mut left = limit;
    for d in draws {
        let mut from = d.index.start;
        while from < d.index.end {
            if left == 0 {
                out.push(vec![]);
                left = limit;
            }
            let n = left.min(d.index.end - from);
            out.last_mut().unwrap().push(Draw { index: from..from + n, ..d.clone() });
            from += n;
            left -= n;
        }
    }
    out
}
fn tiles(size: [u32; 2], pixels: Option<u32>) -> Vec<Rect> {
    let Some(pixels) = pixels else {
        return vec![[0, 0, size[0], size[1]]];
    };
    let side = (pixels.max(4096) as f32).sqrt();
    let count = size.map(|v| (v as f32 / side).ceil().max(1.) as u32);
    let edge = |i: u32, axis: usize| size[axis] * i / count[axis];
    (0..count[0] * count[1])
        .map(|i| {
            let (x, y) = (i % count[0], i / count[0]);
            let (l, t) = (edge(x, 0), edge(y, 1));
            [l, t, edge(x + 1, 0) - l, edge(y + 1, 1) - t]
        })
        .filter(|r| r[2] > 0 && r[3] > 0)
        .collect()
}
fn overlaps(a: Rect, b: Rect) -> bool {
    a[0] < b[0] + b[2] && b[0] < a[0] + a[2] && a[1] < b[1] + b[3] && b[1] < a[1] + a[3]
}

pub fn begin(core: &Rc<Core>, dev: &Device, scene: &SceneGpu, frame: &Frame, view: &View) -> Option<Job> {
    if !scene.ready() || !core.stock.borrow().ready() {
        return None;
    }
    let q = view.quality;
    // A changed picture starts a new average.
    let key = (scene.id, frame.clone(), View { sample: 0, ids: false, time: 0., slice: None, ..view.clone() });
    let same = core.still.borrow().as_ref() == Some(&key);
    let sample = if same { view.sample } else { 0 };
    let shape = Shape::new(view, &q);
    let targets = {
        let mut slot = core.targets.borrow_mut();
        if slot.as_ref().is_none_or(|t| t.shape != shape) {
            // The average lives in the old textures.
            *slot = Some(Rc::new(Targets::new(dev, &core.pipes, &core.stock.borrow(), shape)));
        }
        slot.clone().unwrap()
    };

    let camera = view.camera;
    let axes = ids::basis(&camera);
    let [right, up, back] = axes;
    let aspect = shape.output[0] as f32 / shape.output[1] as f32;
    let tan_y = (camera.fov.to_radians() * 0.5).tan().max(1e-3);
    let tan = [tan_y * aspect, tan_y];
    let distance = (camera.eye - camera.target).len().max(1.);
    let near = (distance * 0.01).clamp(0.2, 5.);
    let size = shape.size.map(|v| v as f32);
    let jitter = if sample == 0 {
        [0.; 2]
    } else {
        [(halton(sample, 2) - 0.5) * 2. / size[0], (halton(sample, 3) - 0.5) * 2. / size[1]]
    };
    let view_proj = view_projection(camera.eye, axes, tan, near, jitter);

    // Parts that can be seen or can throw a shadow.
    let mut solid = vec![];
    let mut ghosts = vec![];
    let mut everything = Bounds::NONE;
    let mut seen_bounds = vec![];
    for (i, part) in scene.parts.iter().enumerate() {
        let opacity = frame.opacity.get(i).copied().unwrap_or(0.);
        if opacity < HIDDEN || part.indices == 0 {
            continue;
        }
        let bounds = part.reach.bounds(&frame.joints);
        let (rect, in_view) = cover(bounds, camera.eye, axes, tan, near, shape.size);
        let closest = v3(
            camera.eye.x.clamp(bounds.min.x, bounds.max.x),
            camera.eye.y.clamp(bounds.min.y, bounds.max.y),
            camera.eye.z.clamp(bounds.min.z, bounds.max.z),
        );
        let draw = Draw {
            part: i as u32,
            kind: part.kind,
            material: part.material,
            index: part.first_index..part.first_index + part.indices,
            vertex: part.first_vertex,
            cut: frame.cut.get(i).is_some_and(|&c| (c as usize) < frame.cuts.len().min(MAX_CUTS)),
            fading: opacity < SOLID,
            opacity,
            group: 0,
            rect,
            in_view,
            in_light: true,
            distance: (closest - camera.eye).len(),
        };
        if part.kind != OVERLAY && opacity >= FAINT {
            everything = everything.union(bounds);
        }
        seen_bounds.push((i as u32, bounds));
        if draw.fading { &mut ghosts } else { &mut solid }.push(draw);
    }
    if everything.is_empty() {
        everything = Bounds { min: camera.target - v3(1., 1., 1.), max: camera.target + v3(1., 1., 1.) };
    }
    let mut wanted = common_keys(&q, view.sample > 0);
    wanted.extend(solid.iter().map(|d: &Draw| surface(d.kind, d.cut, false, &q)));
    wanted.extend(ghosts.iter().map(|d: &Draw| surface(d.kind, d.cut, true, &q)));
    if !core.pipes.want(dev, &wanted) {
        return None;
    }
    *core.still.borrow_mut() = Some(key);

    // The key light hangs over the viewer's left shoulder and turns with the camera.
    let lamp = (right * -0.66 + up * 0.74 + back * 0.50).unit();
    let half_height = tan[1] * distance;
    let focus = half_height * (1. + aspect * aspect).sqrt() * 1.15;
    let light = fit_light(lamp, everything, (camera.target, focus), q.shadow as f32);
    for d in solid.iter_mut().chain(&mut ghosts) {
        let b = seen_bounds.iter().find(|(p, _)| *p == d.part).unwrap().1;
        let (c, r) = (b.centre(), b.radius());
        let at = |row: usize| (0..3).map(|k| light.matrix[k][row] * c.arr()[k]).sum::<f32>() + light.matrix[3][row];
        let r = r / light.half;
        d.in_light = at(0).abs() < 1. + r && at(1).abs() < 1. + r;
    }
    // Same shader together, near parts first; see-through parts from back to front.
    solid.sort_by(|a, b| (a.kind, a.cut, a.material).cmp(&(b.kind, b.cut, b.material)).then(a.distance.total_cmp(&b.distance)));
    group_ghosts(&mut ghosts);

    let texel = 2. * light.half / q.shadow as f32;
    let four = |v: V3, w: f32| [v.x, v.y, v.z, w];
    let ao_radius = (half_height * 0.16).clamp(1.5, 30.);
    let rows: [[f32; 4]; 16] = [
        four(camera.eye, view.time),
        four(right, tan[0]),
        four(up, tan[1]),
        four(back, near),
        [size[0], size[1], shape.output[0] as f32, shape.output[1] as f32],
        four(lamp, 0.11),
        [1.30, 1.215, 1.09, view.exposure.exp2()],
        four(right, 0.),
        four(up, 0.),
        four(back, 1.),
        [light.half, light.range, q.shadow as f32, texel],
        [ao_radius, size[1] * 0.25 / tan[1], 1.35, 0.],
        [view.background[0][0], view.background[0][1], view.background[0][2], 0.012],
        [view.background[1][0], view.background[1][1], view.background[1][2], 0.30],
        [sample as f32, 0., 1. / sample.max(1) as f32, if q.bloom { 0.055 } else { 0. }],
        [0.72, 0.90, 1.0, if view.highlight > 0 { view.highlight_strength } else { 0. }],
    ];
    let mut uniform: Vec<f32> = Vec::with_capacity(FRAME_BYTES as usize / 4);
    uniform.extend(view_proj.iter().chain(&light.matrix).chain(&rows).flatten());
    let pose = dual_quats(&frame.joints, &scene.parents);
    let joints: Vec<f32> = pose.iter().flat_map(|q| q.real.into_iter().chain(q.dual)).collect();
    let mut table: Vec<u32> = Vec::with_capacity(scene.parts.len() * PART_BYTES as usize / 4);
    for (i, part) in scene.parts.iter().enumerate() {
        let [min, max] = scene.boxes[i];
        let label = frame.label.get(i).copied().unwrap_or(0);
        let mark = if view.highlight > 0 && label == view.highlight { 1f32 } else { 0. };
        let cut = frame.cut.get(i).copied().filter(|&c| (c as usize) < frame.cuts.len().min(MAX_CUTS));
        table.extend(min.arr().map(f32::to_bits));
        table.push(part.material);
        table.extend((max - min).arr().map(f32::to_bits));
        table.push((i as u32 + 1) | label << 16);
        table.push(frame.opacity.get(i).copied().unwrap_or(0.).to_bits());
        table.extend([mark.to_bits(), cut.unwrap_or(u32::MAX), 0]);
    }
    let mut cuts: Vec<[f32; 4]> = vec![];
    for c in frame.cuts.iter().take(MAX_CUTS) {
        cuts.extend([four(c.normal, c.offset), four(c.toward, c.position.max(-1e9)), [c.width, 0., 0., 0.]]);
    }
    let mut writes = vec![
        (scene.frame.clone(), bytemuck::cast_slice(&uniform).to_vec()),
        (scene.joints.clone(), bytemuck::cast_slice(&joints).to_vec()),
        (scene.table.clone(), bytemuck::cast_slice(&table).to_vec()),
    ];
    if !cuts.is_empty() {
        writes.push((scene.cuts.clone(), bytemuck::cast_slice(&cuts).to_vec()));
    }

    let work = plan(&solid, &ghosts, shape, view, sample);
    core.job.set(core.job.get() + 1);
    core.side.set(1 - core.side.get());
    Some(Job {
        number: core.job.get(),
        side: core.side.get(),
        total: work.len() as u32,
        work: work.into(),
        sliced: view.slice.is_some(),
        quality: q,
        solid,
        ghosts,
        writes,
        group: scene.group.clone(),
        vertices: scene.vertices.clone(),
        indices: scene.indices.clone(),
        ids: None,
        names: vec![],
        times: None,
        targets,
        core: core.clone(),
    })
}

/// Orders see-through parts from back to front. Parts of the same material and opacity belong
/// together, like the pieces of the skin, and count as one surface.
fn group_ghosts(ghosts: &mut [Draw]) {
    let same = |a: &Draw, b: &Draw| a.material == b.material && (a.opacity - b.opacity).abs() < 1e-3;
    let nearest: Vec<f32> = ghosts
        .iter()
        .map(|a| ghosts.iter().filter(|b| same(a, b)).map(|b| b.distance).fold(f32::MAX, f32::min))
        .collect();
    for (i, near) in nearest.into_iter().enumerate() {
        ghosts[i].group = ghosts.iter().position(|b| same(&ghosts[i], b)).unwrap();
        ghosts[i].distance = near;
    }
    ghosts.sort_by(|a, b| b.distance.total_cmp(&a.distance).then(a.group.cmp(&b.group)));
}

/// Pixels a box may cover, and whether any of it is in the picture.
fn cover(b: Bounds, eye: V3, [right, up, back]: [V3; 3], tan: [f32; 2], near: f32, size: [u32; 2]) -> (Rect, bool) {
    let full = [0, 0, size[0], size[1]];
    let (mut lo, mut hi, mut behind) = ([f32::MAX; 2], [f32::MIN; 2], 0);
    for c in b.corners() {
        let d = c - eye;
        let depth = -d.dot(back);
        if depth < near {
            behind += 1;
            continue;
        }
        let p = [d.dot(right) / (depth * tan[0]), -d.dot(up) / (depth * tan[1])];
        for k in 0..2 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    match behind {
        0 => {}
        8 => return (full, false),
        _ => return (full, true),
    }
    if lo[0] > 1. || lo[1] > 1. || hi[0] < -1. || hi[1] < -1. {
        return (full, false);
    }
    let pixel = |v: f32, k: usize| ((v * 0.5 + 0.5) * size[k] as f32).clamp(0., size[k] as f32);
    let (x, y) = ((pixel(lo[0], 0) - 2.).max(0.) as u32, (pixel(lo[1], 1) - 2.).max(0.) as u32);
    let right = (pixel(hi[0], 0).ceil() as u32 + 2).min(size[0]);
    let bottom = (pixel(hi[1], 1).ceil() as u32 + 2).min(size[1]);
    ([x, y, right - x, bottom - y], true)
}

fn plan(solid: &[Draw], ghosts: &[Draw], shape: Shape, view: &View, sample: u32) -> Vec<Work> {
    let q = &view.quality;
    let triangles = view.slice.map(|s| s.triangles);
    let pixels = view.slice.map(|s| s.pixels);
    // A full-screen filter costs far less per pixel than lighting a surface.
    let light_pixels = pixels.map(|p| p.saturating_mul(4));
    let mut work = vec![];
    let casters: Vec<Draw> =
        solid.iter().chain(ghosts).filter(|d| d.opacity >= FAINT && d.kind != OVERLAY && d.in_light).cloned().collect();
    let seen: Vec<Draw> =
        solid.iter().chain(ghosts).filter(|d| d.opacity >= FAINT && d.kind != OVERLAY && d.in_view).cloned().collect();
    for (i, draws) in batches(&casters, triangles).into_iter().enumerate() {
        work.push(Work::Shadow { draws, first: i == 0 });
    }
    for (i, draws) in batches(&seen, triangles).into_iter().enumerate() {
        work.push(Work::Normals { draws, first: i == 0 });
    }
    let half = shape.size.map(|v| v.div_ceil(2));
    let screen = |work: &mut Vec<Work>, pass, size, pixels: Option<u32>| match pixels {
        None => work.push(Work::Screen { pass, tile: None, first: true }),
        Some(_) => {
            for (i, tile) in tiles(size, pixels).into_iter().enumerate() {
                work.push(Work::Screen { pass, tile: Some(tile), first: i == 0 });
            }
        }
    };
    screen(&mut work, Post::Occlusion, half, light_pixels);
    screen(&mut work, Post::OcclusionBlur, half, light_pixels);
    if view.slice.is_some() {
        let front: Vec<Draw> = solid.iter().filter(|d| d.in_view).cloned().collect();
        for (i, draws) in batches(&front, triangles).into_iter().enumerate() {
            work.push(Work::Depth { draws, first: i == 0 });
        }
    }
    let areas = tiles(shape.size, pixels);
    let last = areas.len() - 1;
    for (i, tile) in areas.into_iter().enumerate() {
        work.push(Work::Main { tile, whole: view.slice.is_none(), first: i == 0, last: i == last });
    }
    if q.counts.scatter {
        screen(&mut work, Post::SoftenX, half, light_pixels);
        screen(&mut work, Post::SoftenY, half, light_pixels);
    }
    if q.bloom {
        work.extend((0..BLOOM).map(|level| Work::Bloom { shrink: true, level }));
        work.extend((0..BLOOM - 1).rev().map(|level| Work::Bloom { shrink: false, level }));
    }
    if sample > 0 {
        screen(&mut work, Post::Gather, shape.size, light_pixels);
        screen(&mut work, Post::PresentGathered, shape.output, light_pixels);
    } else {
        screen(&mut work, Post::Present, shape.output, light_pixels);
    }
    if view.ids {
        work.push(Work::Ids);
    }
    work
}

impl Job {
    /// Submits the next piece, or everything when the view has no `slice`.
    pub fn step(&mut self, dev: &Device, queue: &Queue) -> Progress {
        if self.number != self.core.job.get() {
            self.work.clear();
            return Progress { stopped: true, ..self.progress() };
        }
        for (buffer, bytes) in self.writes.drain(..) {
            queue.write_buffer(&buffer, 0, &bytes);
        }
        let mut encoder = dev.create_command_encoder(&Default::default());
        while let Some(work) = self.work.pop_front() {
            self.record(dev, &mut encoder, &work);
            if self.sliced {
                break;
            }
        }
        if self.work.is_empty()
            && let Some(clock) = &self.core.clock
        {
            self.times = Some(clock.read(dev, &mut encoder, &self.names));
        }
        queue.submit([encoder.finish()]);
        if self.work.is_empty() {
            if let Some(ids) = &self.ids {
                ids.read.start();
            }
            if let Some(times) = &self.times {
                times.read.start();
            }
        }
        self.progress()
    }
    pub fn progress(&self) -> Progress {
        Progress { done: self.total - self.work.len() as u32, total: self.total, stopped: false }
    }
    /// The picture: `Rgba8Unorm`, display-encoded sRGB, opaque. Complete once the job has
    /// finished. The texture of the job before stays untouched until the next job begins.
    pub fn output(&self) -> &Texture {
        &self.targets.outputs[self.side]
    }
    /// The id picture on its way back from the GPU, once the job has finished.
    pub fn take_ids(&mut self) -> Option<IdRead> {
        if self.work.is_empty() { self.ids.take() } else { None }
    }
    /// GPU time of each pass, when the device was made with `Features::TIMESTAMP_QUERY`.
    pub fn take_times(&mut self) -> Option<TimeRead> {
        if self.work.is_empty() { self.times.take() } else { None }
    }

    fn pipe(&self, key: Key) -> RenderPipeline {
        self.core.pipes.get(key).expect("begin() waits for every pipeline")
    }
    fn mesh(&self, pass: &mut RenderPass) {
        pass.set_bind_group(0, &self.group, &[]);
        pass.set_vertex_buffer(0, self.vertices.slice(..));
        pass.set_index_buffer(self.indices.slice(..), IndexFormat::Uint32);
    }
    fn draw(pass: &mut RenderPass, d: &Draw) {
        pass.draw_indexed(d.index.clone(), d.vertex, d.part..d.part + 1);
    }
    fn record(&mut self, dev: &Device, encoder: &mut CommandEncoder, work: &Work) {
        let t = self.targets.clone();
        let core = self.core.clone();
        let number = self.names.len() as u32;
        self.names.push(match work {
            Work::Shadow { .. } => "shadow",
            Work::Normals { .. } => "normals",
            Work::Depth { .. } => "depth",
            Work::Main { .. } => "main",
            Work::Bloom { .. } => "bloom",
            Work::Ids => "ids",
            Work::Screen { pass, .. } => match pass {
                Post::Occlusion => "occlusion",
                Post::OcclusionBlur => "occlusion blur",
                Post::SoftenX | Post::SoftenY => "diffusion",
                _ => "finish",
            },
        });
        let clock = || core.clock.as_ref().and_then(|c| c.mark(number));
        let counts = self.quality.counts;
        let samples = self.quality.samples;
        let load = |first: bool, clear: Color| if first { LoadOp::Clear(clear) } else { LoadOp::Load };
        let color = |view, load, store| {
            Some(RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: None,
                ops: Operations { load, store },
            })
        };
        let depth = |view, load, store| {
            Some(RenderPassDepthStencilAttachment {
                view,
                depth_ops: Some(Operations { load, store }),
                stencil_ops: None,
            })
        };
        let far = |first: bool, value: f32| if first { LoadOp::Clear(value) } else { LoadOp::Load };
        match work {
            Work::Shadow { draws, first } => {
                let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
                    label: Some("shadow"),
                    depth_stencil_attachment: depth(&t.shadow, far(*first, 1.), StoreOp::Store),
                    timestamp_writes: clock(),
                    ..Default::default()
                });
                self.mesh(&mut pass);
                for d in draws {
                    pass.set_pipeline(&self.pipe(Key::Shadow { holes: d.cut || d.fading }));
                    Self::draw(&mut pass, d);
                }
            }
            Work::Normals { draws, first } => {
                let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
                    label: Some("normals"),
                    color_attachments: &[color(&t.half_normal, load(*first, Color::BLACK), StoreOp::Store)],
                    depth_stencil_attachment: depth(&t.half_depth, far(*first, 0.), StoreOp::Store),
                    timestamp_writes: clock(),
                    ..Default::default()
                });
                self.mesh(&mut pass);
                let [w, h] = t.shape.size;
                pass.set_viewport(0., 0., w as f32 * 0.5, h as f32 * 0.5, 0., 1.);
                for d in draws {
                    pass.set_pipeline(&self.pipe(Key::Normals { holes: d.cut || d.fading }));
                    Self::draw(&mut pass, d);
                }
            }
            Work::Depth { draws, first } => {
                let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
                    label: Some("depth"),
                    depth_stencil_attachment: depth(&t.depth, far(*first, 0.), StoreOp::Store),
                    timestamp_writes: clock(),
                    ..Default::default()
                });
                self.mesh(&mut pass);
                for d in draws {
                    pass.set_pipeline(&self.pipe(Key::Depth { cut: d.cut, samples, colors: 0 }));
                    Self::draw(&mut pass, d);
                }
            }
            Work::Main { tile, whole, first, last } => {
                let keep = if *last { StoreOp::Discard } else { StoreOp::Store };
                let attach = |ms: &'_ Option<TextureView>, one: &'_ TextureView| -> (TextureView, Option<TextureView>) {
                    match ms {
                        Some(ms) => (ms.clone(), last.then(|| one.clone())),
                        None => (one.clone(), None),
                    }
                };
                let (a, a_resolve) = attach(&t.color_ms, &t.color);
                let (b, b_resolve) = attach(&t.soft_ms, &t.soft);
                let multi = t.color_ms.is_some();
                let target = |view, resolve_target| {
                    Some(RenderPassColorAttachment {
                        view,
                        depth_slice: None,
                        resolve_target,
                        ops: Operations {
                            load: load(*first, Color::TRANSPARENT),
                            store: if multi { keep } else { StoreOp::Store },
                        },
                    })
                };
                let targets = [target(&a, a_resolve.as_ref()), target(&b, b_resolve.as_ref())];
                let depth_load = if *whole { LoadOp::Clear(0.) } else { LoadOp::Load };
                let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
                    label: Some("main"),
                    color_attachments: &targets[..1 + counts.scatter as usize],
                    depth_stencil_attachment: depth(&t.depth, depth_load, keep),
                    timestamp_writes: clock(),
                    ..Default::default()
                });
                self.mesh(&mut pass);
                pass.set_bind_group(1, &t.lit, &[]);
                pass.set_scissor_rect(tile[0], tile[1], tile[2], tile[3]);
                let here = |d: &&Draw| d.in_view && overlaps(d.rect, *tile);
                let colors = 1 + counts.scatter as u32;
                if *whole {
                    for d in self.solid.iter().filter(here) {
                        pass.set_pipeline(&self.pipe(Key::Depth { cut: d.cut, samples, colors }));
                        Self::draw(&mut pass, d);
                    }
                }
                for d in self.solid.iter().filter(here) {
                    pass.set_pipeline(&self.pipe(surface(d.kind, d.cut, false, &self.quality)));
                    Self::draw(&mut pass, d);
                }
                pass.set_pipeline(&self.pipe(Key::Backdrop { samples, soft: counts.scatter }));
                pass.draw(0..3, 0..1);
                for group in self.ghosts.chunk_by(|a, b| a.group == b.group) {
                    for d in group.iter().filter(here) {
                        pass.set_pipeline(&self.pipe(Key::Depth { cut: d.cut, samples, colors }));
                        Self::draw(&mut pass, d);
                    }
                    for d in group.iter().filter(here) {
                        pass.set_pipeline(&self.pipe(surface(d.kind, d.cut, true, &self.quality)));
                        Self::draw(&mut pass, d);
                    }
                }
            }
            Work::Screen { pass: which, tile, first } => {
                let (view, group) = match which {
                    Post::Occlusion => (&t.contact[0], &t.occlusion),
                    Post::OcclusionBlur => (&t.contact[1], &t.occlusion_blur),
                    Post::SoftenX => (&t.soft_half[0], &t.soften[0]),
                    Post::SoftenY => (&t.soft_half[1], &t.soften[1]),
                    Post::Gather => (&t.gathered, &t.finish),
                    Post::Present => (&t.output_views[self.side], &t.finish),
                    Post::PresentGathered => (&t.output_views[self.side], &t.finish_gathered),
                    Post::ShrinkFirst | Post::Shrink | Post::Grow => unreachable!("bloom has its own work"),
                };
                // The average builds on what is there.
                let fresh = *first && *which != Post::Gather;
                let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
                    label: Some("screen"),
                    color_attachments: &[color(view, load(fresh, Color::BLACK), StoreOp::Store)],
                    timestamp_writes: clock(),
                    ..Default::default()
                });
                if let Some([x, y, w, h]) = *tile {
                    pass.set_scissor_rect(x, y, w, h);
                }
                pass.set_pipeline(&self.pipe(Key::Post(*which, counts)));
                pass.set_bind_group(0, &self.group, &[]);
                pass.set_bind_group(1, group, &[]);
                pass.draw(0..3, 0..1);
            }
            Work::Bloom { shrink, level } => {
                let (view, group, which) = match (shrink, level) {
                    (true, 0) => (&t.bloom[0], &t.shrink[0], Post::ShrinkFirst),
                    (true, l) => (&t.bloom[*l], &t.shrink[*l], Post::Shrink),
                    (false, l) => (&t.bloom_up[*l], &t.grow[*l], Post::Grow),
                };
                let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
                    label: Some("bloom"),
                    color_attachments: &[color(view, load(true, Color::BLACK), StoreOp::Store)],
                    timestamp_writes: clock(),
                    ..Default::default()
                });
                pass.set_pipeline(&self.pipe(Key::Post(which, counts)));
                pass.set_bind_group(0, &self.group, &[]);
                pass.set_bind_group(1, group, &[]);
                pass.draw(0..3, 0..1);
            }
            Work::Ids => self.record_ids(dev, encoder, &t, clock()),
        }
    }
    fn record_ids(
        &mut self,
        dev: &Device,
        encoder: &mut CommandEncoder,
        t: &Targets,
        timestamp_writes: Option<RenderPassTimestampWrites>,
    ) {
        let [width, height] = t.shape.ids;
        {
            let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
                label: Some("ids"),
                color_attachments: &[Some(RenderPassColorAttachment {
                    view: &t.ids_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: Operations { load: LoadOp::Clear(Color::TRANSPARENT), store: StoreOp::Store },
                })],
                depth_stencil_attachment: Some(RenderPassDepthStencilAttachment {
                    view: &t.ids_depth,
                    depth_ops: Some(Operations { load: LoadOp::Clear(0.), store: StoreOp::Discard }),
                    stencil_ops: None,
                }),
                timestamp_writes,
                ..Default::default()
            });
            self.mesh(&mut pass);
            pass.set_pipeline(&self.pipe(Key::Ids));
            for d in self.solid.iter().filter(|d| d.in_view) {
                Self::draw(&mut pass, d);
            }
        }
        let row = (width * 8).next_multiple_of(COPY_BYTES_PER_ROW_ALIGNMENT);
        let size = u64::from(row * height);
        let mut pool = self.core.readbacks.borrow_mut();
        pool.retain(|b| b.size() == size);
        let buffer = pool.pop().unwrap_or_else(|| Readback::make(dev, size));
        encoder.copy_texture_to_buffer(
            t.ids.as_image_copy(),
            TexelCopyBufferInfo {
                buffer: &buffer,
                layout: TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: None },
            },
            Extent3d { width, height, depth_or_array_layers: 1 },
        );
        self.ids = Some(IdRead { core: self.core.clone(), read: Readback::new(buffer), row, width, height });
    }
}

/// An id picture being copied back. Ask [`IdRead::get`] now and then; it never waits.
pub struct IdRead {
    core: Rc<Core>,
    read: Readback,
    row: u32,
    width: u32,
    height: u32,
}
impl IdRead {
    /// `None` while the copy is on its way. Natively, poll the device to move it along.
    pub fn get(&self) -> Option<Result<IdMap, String>> {
        let map = self.read.get(|bytes| {
            let mut map = IdMap { width: self.width, height: self.height, ..Default::default() };
            for row in bytes.chunks_exact(self.row as usize) {
                let (cells, _) = row[..self.width as usize * 8].as_chunks::<4>();
                for [id, depth] in cells.as_chunks::<2>().0 {
                    map.ids.push(u32::from_le_bytes(*id));
                    map.depth.push(f32::from_le_bytes(*depth));
                }
            }
            map
        })?;
        self.core.readbacks.borrow_mut().push(self.read.buffer.clone());
        Some(map)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn draw(part: u32, from: u32, to: u32) -> Draw {
        Draw {
            part,
            kind: 0,
            material: 0,
            index: from..to,
            vertex: 0,
            cut: false,
            fading: false,
            opacity: 1.,
            group: 0,
            rect: [0, 0, 10, 10],
            in_view: true,
            in_light: true,
            distance: 0.,
        }
    }
    #[test]
    fn batches_respect_the_limit_and_lose_nothing() {
        let draws = [draw(0, 0, 900), draw(1, 900, 930), draw(2, 930, 4500)];
        let out = batches(&draws, Some(200));
        let sizes: Vec<u32> = out.iter().map(|b| b.iter().map(|d| d.index.len() as u32 / 3).sum()).collect();
        assert!(sizes.iter().all(|&s| s <= 200), "{sizes:?}");
        assert_eq!(sizes.iter().sum::<u32>(), 1500);
        assert_eq!(batches(&draws, None).len(), 1);
        assert_eq!(batches(&[], Some(200)).len(), 1, "an empty pass still clears its target");
    }
    #[test]
    fn tiles_cover_every_pixel_once() {
        for (size, pixels) in [([1920, 1080], 200_000), ([901, 1601], 50_000), ([7, 3], 10)] {
            let t = tiles(size, Some(pixels));
            assert_eq!(t.iter().map(|r| r[2] * r[3]).sum::<u32>(), size[0] * size[1]);
            assert!(t.iter().all(|r| r[2] * r[3] <= pixels.max(4096) + size[0] + size[1]));
            assert!(t.iter().enumerate().all(|(i, a)| t[..i].iter().all(|b| !overlaps(*a, *b))));
        }
    }
    #[test]
    fn see_through_parts_of_one_kind_form_one_layer() {
        let ghost = |part, material, distance| Draw { material, distance, opacity: 0.2, ..draw(part, 0, 3) };
        // Two pieces of skin, one near and one far, around a muscle.
        let mut g = [ghost(0, 7, 100.), ghost(1, 3, 150.), ghost(2, 7, 300.)];
        group_ghosts(&mut g);
        assert_eq!(g.each_ref().map(|d| d.part), [1, 0, 2], "muscle first, then all of the skin");
        assert_eq!(g[1].group, g[2].group);
        assert_ne!(g[0].group, g[1].group);
    }
    #[test]
    fn a_box_knows_where_it_is_on_screen() {
        let axes = [V3::X, V3::Y, V3::Z];
        let at = |c: V3, r: f32| {
            let half = v3(r, r, r);
            cover(Bounds { min: c - half, max: c + half }, v3(0., 0., 100.), axes, [0.5, 0.5], 1., [1000, 1000])
        };
        let (rect, seen) = at(V3::ZERO, 5.);
        assert!(seen && rect[0] > 420 && rect[0] < 450 && rect[2] < 160, "{rect:?}");
        assert!(!at(v3(200., 0., 0.), 5.).1);
        assert!(!at(v3(0., 0., 200.), 5.).1, "behind the camera");
        assert!(at(v3(0., 0., 100.), 5.).1, "around the camera");
    }
}
