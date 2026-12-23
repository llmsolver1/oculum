//! One picture being drawn, a step at a time.
use super::canvas::{Canvas, Shot};
use super::ids::IdMap;
use super::pipelines::{Key, Post, Studio};
use super::plan::{Draw, FAINT, HIDDEN, FLUID, Order, Piece, SOLID, Work, Shadows, cover, group_ghosts, has_body, join_tiles, overlaps};
use super::pose::{Bounds, Mat4, fit_light, rows_of, view_projection};
use super::readback::{Readback, TimeRead};
use super::targets::{Shape, Targets};
use super::upload::{FRAME_BYTES, MAX_CUTS, PART_BYTES, SceneGpu};
use super::{Core, Quality, View, ids};
use crate::math::{Affine, V3, v3};
use crate::script::{FLOW_PERIOD, Frame, FrameCut};
use crate::spray::{MAX_MOTES, SprayKind};
use std::collections::VecDeque;
use std::rc::Rc;
use wgpu::*;

pub const VIGNETTE: f32 = 0.30;
const _: () = assert!(FLOW_PERIOD == super::shaders::FLOW_PERIOD);

/// Everything the shadow map depends on.
#[derive(Clone, PartialEq)]
pub struct ShadowKey {
    scene: u64,
    matrix: Mat4,
    joints: Vec<Affine>,
    /// Part and opacity of each caster.
    casters: Vec<(u32, f32)>,
    cuts: Vec<FrameCut>,
}

/// What the shadow map of the resting parts holds: parts, each with its pose and opacity.
pub struct Resting {
    scene: u64,
    matrix: Mat4,
    parts: Vec<(u32, u64)>,
}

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

pub struct Job {
    core: Rc<Core>,
    targets: Rc<Targets>,
    canvas: Canvas,
    shot: Shot,
    sample: u32,
    number: u64,
    work: VecDeque<(Work, Piece)>,
    total: u32,
    shadow: Option<ShadowKey>,
    resting: Option<Resting>,
    /// The targets are kept for the next picture.
    keeps: bool,
    sliced: bool,
    quality: Quality,
    solid: Vec<Draw>,
    ghosts: Vec<Draw>,
    /// Uniforms, written with the first step.
    writes: Vec<(Buffer, Vec<u8>)>,
    group: BindGroup,
    vertices: Buffer,
    indices: Buffer,
    motes: Buffer,
    /// Pieces in the air.
    air: u32,
    /// Rectangles that are new, if the rest is kept.
    only: Option<Vec<[u32; 4]>>,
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
        Key::Motes { samples: q.samples, soft: q.counts.scatter },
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
    posts.push(Post::Distances);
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

fn color(view: &TextureView, load: LoadOp<Color>, store: StoreOp) -> Option<RenderPassColorAttachment<'_>> {
    Some(RenderPassColorAttachment { view, depth_slice: None, resolve_target: None, ops: Operations { load, store } })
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

pub fn begin(
    core: &Rc<Core>,
    dev: &Device,
    scene: &SceneGpu,
    frame: &Frame,
    view: &View,
    canvas: &Canvas,
) -> Option<Job> {
    if !scene.ready() || !core.stock.borrow().ready() {
        return None;
    }
    let q = view.quality;
    let key = (scene.id, frame.clone(), View { refine: false, ids: false, time: 0., slice: None, tiles: None, ..view.clone() });
    let shape = Shape::new(canvas.size(), &q);
    // A changed picture starts a new average.
    let sample = if view.refine { canvas.inner.next_sample(&key, shape.size) } else { 0 };
    let targets = {
        let mut slot = core.targets.borrow_mut();
        if slot.as_ref().is_none_or(|t| t.shape != shape) {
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
            fading: opacity < SOLID || part.kind == FLUID,
            opacity,
            group: 0,
            rect,
            in_view,
            in_light: true,
            distance: (closest - camera.eye).len(),
        };
        if has_body(part.kind) && opacity >= FAINT {
            everything = everything.union(bounds);
        }
        seen_bounds.push((i as u32, bounds));
        if draw.fading { &mut ghosts } else { &mut solid }.push(draw);
    }
    if everything.is_empty() {
        everything = Bounds { min: camera.target - v3(1., 1., 1.), max: camera.target + v3(1., 1., 1.) };
    }
    let mut wanted = common_keys(&q, view.refine);
    wanted.extend(solid.iter().map(|d: &Draw| surface(d.kind, d.cut, false, &q)));
    wanted.extend(ghosts.iter().map(|d: &Draw| surface(d.kind, d.cut, true, &q)));
    if view.tiles.is_some() {
        wanted.extend([Key::Wipe { samples: 1, colors: true }, Key::Wipe { samples: q.samples, colors: false }]);
    }
    if !core.pipes.want(dev, &wanted) {
        return None;
    }
    // From here on the targets belong to this picture.
    let held = targets.holds.replace(0);
    let only = view.tiles.as_ref().filter(|t| t.after == held && held != 0).map(|t| {
        let grid = shape.size.map(|v| v.div_ceil(t.side));
        join_tiles(&t.stale, grid, t.side, shape.size)
    });

    // The key light hangs over the viewer's left shoulder and turns with the camera.
    let lamp = view.lamp.map_or_else(|| super::reuse::Lamp::over(&camera), |l| l.toward);
    let half_height = tan[1] * distance;
    let focus = half_height * (1. + aspect * aspect).sqrt() * 1.15;
    let light = match view.lamp {
        Some(l) => fit_light(lamp, Bounds { min: l.min, max: l.max }, (l.centre, l.radius), q.shadow as f32),
        None => fit_light(lamp, everything, (camera.target, focus), q.shadow as f32),
    };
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
        [ao_radius, size[1] * 0.25 / tan[1], 1.35, if view.brief { 0.45 } else { 1. }],
        [view.background[0][0], view.background[0][1], view.background[0][2], 0.012],
        [view.background[1][0], view.background[1][1], view.background[1][2], VIGNETTE],
        [sample as f32, 0., 1. / sample.max(1) as f32, if q.bloom { 0.055 } else { 0. }],
        [0.72, 0.90, 1.0, if view.highlight > 0 { view.highlight_strength } else { 0. }],
    ];
    let mut uniform: Vec<f32> = Vec::with_capacity(FRAME_BYTES as usize / 4);
    uniform.extend(view_proj.iter().chain(&light.matrix).chain(&rows).flatten());
    let joints = rows_of(&frame.joints, &scene.parents);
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
        table.extend([mark.to_bits(), cut.unwrap_or(u32::MAX), u32::from_le_bytes(part.reach.top)]);
        // Whole periods look the same; the rest keeps its precision.
        let flow = frame.flow.get(i).copied().unwrap_or(0.).rem_euclid(FLOW_PERIOD);
        table.push(flow.to_bits());
        table.extend(part.reach.axis.arr().map(f32::to_bits));
        table.extend([frame.glass.get(i).copied().unwrap_or(0.).to_bits()]);
        table.extend([frame.pace.get(i).copied().unwrap_or(0.).to_bits(), 0, 0]);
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
    if !frame.motes.is_empty() {
        let rows = frame.motes.iter().take(MAX_MOTES).map(|m| {
            let (p, v) = (m.at, m.velocity);
            let drop = f32::from(m.kind == SprayKind::Drops);
            [[p.x, p.y, p.z, m.size], [v.x, v.y, v.z, m.seed], [m.age, drop, 0., 0.]]
        });
        writes.push((scene.motes.clone(), bytemuck::cast_slice(&rows.collect::<Vec<_>>()).to_vec()));
    }
    if !cuts.is_empty() {
        writes.push((scene.cuts.clone(), bytemuck::cast_slice(&cuts).to_vec()));
    }

    let casters = solid.iter().chain(&ghosts).filter(|d| d.opacity >= FAINT && has_body(d.kind) && d.in_light);
    let shadow = ShadowKey {
        scene: scene.id,
        matrix: light.matrix,
        joints: frame.joints.clone(),
        casters: casters.map(|d| (d.part, d.opacity)).collect(),
        cuts: frame.cuts.clone(),
    };
    let drawn = targets.shadow_key.borrow().as_ref() == Some(&shadow);
    // With a lamp that stays, parts that rest are drawn once.
    let mut resting = None;
    let mut rests: Vec<u32> = vec![];
    let split = view.lamp.is_some() && !drawn;
    let mut anew = false;
    if split {
        let now: Vec<(u32, u64)> = shadow.casters.iter().map(|&(p, opacity)| (p, scene.state(p as usize, frame, opacity))).collect();
        let kept = targets.resting_key.borrow();
        let holds = kept.as_ref().filter(|r| r.scene == scene.id && r.matrix == light.matrix && r.parts.iter().all(|p| now.contains(p)));
        match holds {
            Some(r) => rests = r.parts.iter().map(|p| p.0).collect(),
            None => {
                // What has not moved since the last picture.
                let before = targets.casters.borrow();
                let parts: Vec<_> = now.iter().filter(|p| before.is_empty() || before.contains(p)).copied().collect();
                rests = parts.iter().map(|p| p.0).collect();
                resting = Some(Resting { scene: scene.id, matrix: light.matrix, parts });
                anew = true;
            }
        }
        drop(kept);
        *targets.casters.borrow_mut() = now;
    }
    let in_rest = |part: u32| rests.contains(&part);
    let order = Order {
        solid: &solid,
        ghosts: &ghosts,
        shape,
        quality: q,
        slice: view.slice,
        shadow: match (drawn, split) {
            (true, _) => Shadows::Ready,
            (false, false) => Shadows::All,
            (false, true) => Shadows::Split { resting: anew, rests: &in_rest },
        },
        only: only.as_deref(),
        ids: view.ids,
        refine: view.refine,
    };
    let work: VecDeque<(Work, Piece)> = order
        .work()
        .into_iter()
        .map(|w| {
            let piece = order.piece(&w);
            (w, piece)
        })
        .collect();
    core.job.set(core.job.get() + 1);
    Some(Job {
        number: core.job.get(),
        canvas: canvas.clone(),
        shot: Shot { key, centre: everything.centre(), radius: everything.radius() },
        sample,
        shadow: Some(shadow),
        resting,
        keeps: view.tiles.is_some(),
        only,
        total: work.len() as u32,
        work,
        sliced: view.slice.is_some(),
        quality: q,
        solid,
        ghosts,
        writes,
        group: scene.group.clone(),
        vertices: scene.vertices.clone(),
        indices: scene.indices.clone(),
        motes: scene.motes.clone(),
        air: frame.motes.len().min(MAX_MOTES) as u32,
        ids: None,
        names: vec![],
        times: None,
        targets,
        core: core.clone(),
    })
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
        while let Some((work, _)) = self.work.pop_front() {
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
    /// For [`super::Tiles::after`].
    pub fn number(&self) -> u64 {
        self.number
    }
    pub fn progress(&self) -> Progress {
        Progress { done: self.total - self.work.len() as u32, total: self.total, stopped: false }
    }
    /// What is left to do, in order. The next step does the first piece, or all of them when the
    /// view has no `slice`.
    pub fn pieces(&self) -> impl Iterator<Item = Piece> + '_ {
        self.work.iter().map(|(_, piece)| *piece)
    }
    /// The id picture on its way back from the GPU, once the job has finished.
    pub fn take_ids(&mut self) -> Option<IdRead> {
        if self.work.is_empty() { self.ids.take() } else { None }
    }
    /// GPU time of each piece, when the device was made with `Features::TIMESTAMP_QUERY`.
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
        self.names.push(work.name());
        let span = |first, last| core.clock.as_ref().and_then(|c| c.mark(number, first, last));
        let clock = || span(true, true);
        let counts = self.quality.counts;
        let samples = self.quality.samples;
        let load = |first: bool, clear: Color| if first { LoadOp::Clear(clear) } else { LoadOp::Load };
        let depth = |view, load, store| {
            Some(RenderPassDepthStencilAttachment {
                view,
                depth_ops: Some(Operations { load, store }),
                stencil_ops: None,
            })
        };
        // The rectangle around everything that is new.
        let region = self.only.as_ref().map(|r| {
            let l = r.iter().map(|r| r[0]).min().unwrap_or(0);
            let u = r.iter().map(|r| r[1]).min().unwrap_or(0);
            [l, u, r.iter().map(|r| r[0] + r[2]).max().unwrap_or(1) - l, r.iter().map(|r| r[1] + r[3]).max().unwrap_or(1) - u]
        });
        let far = |first: bool, value: f32| if first { LoadOp::Clear(value) } else { LoadOp::Load };
        match work {
            Work::ShadowCopy => {
                t.shadow_key.take();
                t.copy_resting(dev, encoder);
                // The clock counts passes; this has none.
                let mark = encoder.begin_render_pass(&RenderPassDescriptor {
                    label: Some("shadow copied"),
                    depth_stencil_attachment: depth(&t.shadow, LoadOp::Load, StoreOp::Store),
                    timestamp_writes: clock(),
                    ..Default::default()
                });
                drop(mark);
            }
            Work::Shadow { draws, first, last, rest } => {
                if *rest {
                    if *first {
                        t.resting_key.take();
                    }
                    if *last {
                        *t.resting_key.borrow_mut() = self.resting.take();
                    }
                } else {
                    if *first {
                        t.shadow_key.take();
                    }
                    if *last {
                        *t.shadow_key.borrow_mut() = self.shadow.take();
                    }
                }
                let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
                    label: Some("shadow"),
                    depth_stencil_attachment: depth(if *rest { &t.resting(dev).1 } else { &t.shadow }, far(*first, 1.), StoreOp::Store),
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
                    color_attachments: &[color(&t.half_normal, load(*first && region.is_none(), Color::BLACK), StoreOp::Store)],
                    depth_stencil_attachment: depth(&t.half_depth, far(*first && region.is_none(), 0.), StoreOp::Store),
                    timestamp_writes: clock(),
                    ..Default::default()
                });
                self.mesh(&mut pass);
                let [w, h] = t.shape.size;
                if let Some([x, y, rw, rh]) = region {
                    let half = t.shape.size.map(|v| v.div_ceil(2));
                    let (l, u) = (x / 2, y / 2);
                    pass.set_scissor_rect(l, u, (x + rw).div_ceil(2).min(half[0]) - l, (y + rh).div_ceil(2).min(half[1]) - u);
                    if *first {
                        pass.set_pipeline(&self.pipe(Key::Wipe { samples: 1, colors: true }));
                        pass.draw(0..3, 0..1);
                    }
                }
                pass.set_viewport(0., 0., w as f32 * 0.5, h as f32 * 0.5, 0., 1.);
                for d in draws {
                    pass.set_pipeline(&self.pipe(Key::Normals { holes: d.cut }));
                    Self::draw(&mut pass, d);
                }
            }
            Work::Depth { draws, first } => {
                let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
                    label: Some("depth"),
                    depth_stencil_attachment: depth(&t.depth, far(*first && region.is_none(), 0.), StoreOp::Store),
                    timestamp_writes: clock(),
                    ..Default::default()
                });
                self.mesh(&mut pass);
                if let Some([x, y, w, h]) = region {
                    pass.set_scissor_rect(x, y, w, h);
                    if *first {
                        pass.set_pipeline(&self.pipe(Key::Wipe { samples, colors: false }));
                        pass.draw(0..3, 0..1);
                    }
                }
                for d in draws {
                    pass.set_pipeline(&self.pipe(Key::Depth { cut: d.cut, samples, colors: 0 }));
                    Self::draw(&mut pass, d);
                }
            }
            Work::Main { tiles, whole, first, last } => {
                let keep = if *last && !self.keeps { StoreOp::Discard } else { StoreOp::Store };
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
                pass.set_bind_group(1, &t.lit, &[]);
                for tile in tiles {
                self.mesh(&mut pass);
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
                if self.air > 0 {
                    pass.set_pipeline(&self.pipe(Key::Motes { samples, soft: counts.scatter }));
                    pass.set_vertex_buffer(0, self.motes.slice(..));
                    pass.draw(0..24, 0..self.air);
                    pass.set_vertex_buffer(0, self.vertices.slice(..));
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
            }
            Work::Screen { pass: which, tile, first } => {
                let (view, group) = match which {
                    Post::Occlusion => (&t.contact[0], &t.occlusion),
                    Post::OcclusionBlur => (&t.contact[1], &t.occlusion_blur),
                    Post::SoftenX => (&t.soft_half[0], &t.soften[0]),
                    Post::SoftenY => (&t.soft_half[1], &t.soften[1]),
                    _ => unreachable!("not a half-size filter"),
                };
                let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
                    label: Some("screen"),
                    color_attachments: &[color(view, load(*first, Color::BLACK), StoreOp::Store)],
                    timestamp_writes: clock(),
                    ..Default::default()
                });
                pass.set_scissor_rect(tile[0], tile[1], tile[2], tile[3]);
                pass.set_pipeline(&self.pipe(Key::Post(*which, counts)));
                pass.set_bind_group(0, &self.group, &[]);
                pass.set_bind_group(1, group, &[]);
                pass.draw(0..3, 0..1);
            }
            Work::Finish { refine } => {
                let c = &self.canvas.inner;
                let mut full = |which, view: &TextureView, group: &BindGroup, keep: bool, time| {
                    let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
                        label: Some("finish"),
                        color_attachments: &[color(view, load(!keep, Color::BLACK), StoreOp::Store)],
                        timestamp_writes: time,
                        ..Default::default()
                    });
                    pass.set_pipeline(&self.pipe(Key::Post(which, counts)));
                    pass.set_bind_group(0, &self.group, &[]);
                    pass.set_bind_group(1, group, &[]);
                    pass.draw(0..3, 0..1);
                };
                if *refine {
                    let average = c.average(dev, t.shape.size);
                    let group = t.finish_average(dev, &core.pipes, &average);
                    // The first sample replaces what is there.
                    full(Post::Gather, &average, &t.finish, self.sample > 1, span(true, false));
                    full(Post::PresentGathered, &c.color_view, &group, false, None);
                } else {
                    full(Post::Present, &c.color_view, &t.finish, false, span(true, false));
                }
                full(Post::Distances, &c.depth_view, &t.occlusion, false, span(false, true));
                if self.keeps {
                    t.holds.set(self.number);
                }
                c.done(self.shot.clone(), self.sample);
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
            let clear = self.ghosts.iter().filter(|d| d.kind == FLUID && d.opacity >= FAINT);
            for d in self.solid.iter().chain(clear).filter(|d| d.in_view) {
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
