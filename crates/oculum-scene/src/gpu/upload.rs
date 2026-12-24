//! A scene on the GPU.
use super::pipelines::{MOTE_BYTES, Pipelines};
use super::pose::{JointRow, Reach, reach};
use crate::format::{MAX_JOINTS, Scene, VERTEX_BYTES};
use crate::spray::MAX_MOTES;
use std::sync::atomic::{AtomicU64, Ordering};
use wgpu::*;

pub const MAX_CUTS: usize = 16;
/// Size of `Frame` in `scene.wgsl`.
pub const FRAME_BYTES: u64 = 2 * 64 + 16 * 16;
pub const PART_BYTES: u64 = 80;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct MaterialRow {
    albedo: [f32; 3],
    roughness: f32,
    accent: [f32; 3],
    metal: f32,
    scatter: [f32; 3],
    wet: f32,
    relief: f32,
    feature: f32,
    surface: u32,
    spare: u32,
}

pub struct PartInfo {
    pub first_index: u32,
    pub indices: u32,
    pub first_vertex: i32,
    pub kind: u32,
    pub material: u32,
    pub reach: Reach,
}

/// Buffers of one scene. Fill it with [`SceneGpu::feed`] before drawing.
pub struct SceneGpu {
    pub(super) id: u64,
    pub(super) parts: Vec<PartInfo>,
    pub(super) boxes: Vec<[crate::math::V3; 2]>,
    pub(super) parents: Vec<Option<u8>>,
    pub(super) vertices: Buffer,
    pub(super) indices: Buffer,
    pub(super) frame: Buffer,
    pub(super) joints: Buffer,
    pub(super) table: Buffer,
    pub(super) cuts: Buffer,
    pub(super) motes: Buffer,
    pub(super) group: BindGroup,
    sent: usize,
    total: usize,
    vertex_bytes: usize,
}

fn bind(binding: u32, buffer: &Buffer) -> BindGroupEntry<'_> {
    BindGroupEntry { binding, resource: buffer.as_entire_binding() }
}

impl SceneGpu {
    pub(super) fn new(dev: &Device, queue: &Queue, pipes: &Pipelines, scene: &Scene, [vertex_bytes, index_bytes]: [usize; 2]) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let buffer = |label, size: u64, usage| {
            dev.create_buffer(&BufferDescriptor {
                label: Some(label),
                size: size.max(16),
                usage: usage | BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let rows: Vec<MaterialRow> = scene
            .materials
            .iter()
            .map(|m| MaterialRow {
                albedo: m.albedo,
                roughness: m.roughness,
                accent: m.accent,
                metal: m.metal,
                scatter: m.scatter,
                wet: m.wet,
                relief: m.relief,
                feature: m.feature.max(1e-3),
                surface: m.surface as u32,
                spare: 0,
            })
            .collect();
        let materials = buffer("materials", size_of_val(&rows[..]) as u64, BufferUsages::STORAGE);
        queue.write_buffer(&materials, 0, bytemuck::cast_slice(&rows));
        let frame = buffer("frame", FRAME_BYTES, BufferUsages::UNIFORM);
        let joints = buffer("joints", size_of::<JointRow>() as u64 * MAX_JOINTS as u64, BufferUsages::UNIFORM);
        let table = buffer("parts", PART_BYTES * scene.parts.len().max(1) as u64, BufferUsages::STORAGE);
        let cuts = buffer("cuts", 48 * MAX_CUTS as u64, BufferUsages::UNIFORM);
        let group = dev.create_bind_group(&BindGroupDescriptor {
            label: Some("scene"),
            layout: &pipes.layouts.scene,
            entries: &[bind(0, &frame), bind(1, &joints), bind(2, &table), bind(3, &materials), bind(4, &cuts)],
        });
        SceneGpu {
            id: NEXT.fetch_add(1, Ordering::Relaxed),
            parts: Vec::with_capacity(scene.parts.len()),
            boxes: scene.parts.iter().map(|p| [p.min, p.max]).collect(),
            parents: scene.joints.iter().map(|j| j.parent).collect(),
            vertices: buffer("vertices", vertex_bytes as u64, BufferUsages::VERTEX),
            indices: buffer("indices", index_bytes as u64, BufferUsages::INDEX),
            frame,
            joints,
            table,
            cuts,
            motes: buffer("motes", MOTE_BYTES * MAX_MOTES as u64, BufferUsages::VERTEX),
            group,
            sent: 0,
            total: vertex_bytes + index_bytes,
            vertex_bytes,
        }
    }
    /// The parts were measured somewhere else.
    pub(super) fn measured(&mut self, scene: &Scene, reaches: Vec<Reach>) {
        for reach in reaches.into_iter().take(scene.parts.len()) {
            self.add(scene, reach);
        }
    }
    /// Uploads about `bytes` more of `scene`, which must be the scene this was made from.
    /// Returns the fraction done.
    pub fn feed(&mut self, queue: &Queue, scene: &Scene, bytes: usize) -> f32 {
        // Bounds of a part are measured when its vertices go up, so that cost is spread too.
        let mut left = bytes.max(4) & !3;
        while left > 0 && !self.ready() {
            if self.sent < self.vertex_bytes {
                let n = left.min(self.vertex_bytes - self.sent);
                queue.write_buffer(&self.vertices, self.sent as u64, &scene.vertices[self.sent..self.sent + n]);
                self.sent += n;
                left -= n;
                self.measure(scene, self.sent / VERTEX_BYTES);
            } else if self.sent < self.total {
                let from = (self.sent - self.vertex_bytes) / 4;
                let n = (left / 4).min(scene.indices.len() - from);
                queue.write_buffer(&self.indices, from as u64 * 4, bytemuck::cast_slice(&scene.indices[from..from + n]));
                self.sent += n * 4;
                left -= n * 4;
            } else {
                self.measure(scene, usize::MAX);
            }
        }
        if self.total == 0 { 1. } else { self.sent as f32 / self.total as f32 }
    }
    fn measure(&mut self, scene: &Scene, vertices: usize) {
        while let Some(p) = scene.parts.get(self.parts.len()) {
            if (p.first_vertex + p.vertices) as usize > vertices {
                break;
            }
            self.add(scene, reach(scene, self.parts.len()));
        }
    }
    fn add(&mut self, scene: &Scene, reach: Reach) {
        let p = &scene.parts[self.parts.len()];
        self.parts.push(PartInfo {
            first_index: p.first_index,
            indices: p.indices,
            first_vertex: p.first_vertex as i32,
            kind: scene.materials[p.material as usize].surface as u32,
            material: p.material as u32,
            reach,
        });
    }
    /// The bytes that are missing next, at most `most`: whether they are indices, and which. For a scene
    /// whose data is not in this memory (see [`super::Prepared`]).
    pub fn wants(&self, most: usize) -> Option<(bool, std::ops::Range<usize>)> {
        let (from, end, past) = match self.sent {
            sent if sent < self.vertex_bytes => (sent, self.vertex_bytes, 0),
            sent if sent < self.total => (sent, self.total, self.vertex_bytes),
            _ => return None,
        };
        let to = end.min(from + (most.max(4) & !3));
        Some((past > 0 || self.vertex_bytes == 0, from - past..to - past))
    }
    /// Uploads what [`Self::wants`] asked for. Returns the fraction done.
    pub fn put(&mut self, queue: &Queue, bytes: &[u8]) -> f32 {
        let (buffer, at) = if self.sent < self.vertex_bytes { (&self.vertices, self.sent) } else { (&self.indices, self.sent - self.vertex_bytes) };
        queue.write_buffer(buffer, at as u64, bytes);
        self.sent += bytes.len();
        self.sent as f32 / self.total.max(1) as f32
    }
    /// Pose, cut and opacity of a part as one number: equal numbers throw the same shadow.
    pub(super) fn state(&self, part: usize, frame: &crate::script::Frame, opacity: f32) -> u64 {
        use std::hash::{DefaultHasher, Hash, Hasher};
        let mut hash = DefaultHasher::new();
        for (j, min, max) in &self.parts[part].reach.joints {
            for c in [*min, *max, crate::math::v3(min.x, max.y, min.z)] {
                let at = frame.joints[*j as usize].apply(c).arr();
                at.map(|v| (v / super::reuse::STILL).round() as i64).hash(&mut hash);
            }
        }
        opacity.to_bits().hash(&mut hash);
        if let Some(cut) = frame.cut.get(part).and_then(|&c| frame.cuts.get(c as usize)) {
            cut.position.to_bits().hash(&mut hash);
        }
        hash.finish()
    }
    pub fn ready(&self) -> bool {
        self.sent == self.total && self.parts.len() == self.boxes.len()
    }
    /// The joint that carries most of a part, for [`super::ids::Anchor`].
    pub fn main_joint(&self, part: usize) -> usize {
        self.parts[part].reach.top[0] as usize
    }
}
