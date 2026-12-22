//! Buffers on their way back from the GPU. Nothing here waits.
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};
use wgpu::*;

const PENDING: u8 = 0;
const MAPPED: u8 = 1;
const FAILED: u8 = 2;

pub struct Readback {
    pub buffer: Buffer,
    state: Arc<AtomicU8>,
}
impl Readback {
    pub fn new(buffer: Buffer) -> Readback {
        Readback { buffer, state: Default::default() }
    }
    pub fn make(dev: &Device, size: u64) -> Buffer {
        dev.create_buffer(&BufferDescriptor {
            label: Some("readback"),
            size,
            usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
            mapped_at_creation: false,
        })
    }
    /// Call after the copy into the buffer is submitted.
    pub fn start(&self) {
        let state = self.state.clone();
        self.buffer.map_async(MapMode::Read, .., move |result| {
            state.store(if result.is_ok() { MAPPED } else { FAILED }, Ordering::Release);
        });
    }
    /// `None` while the copy is on its way. Gives the bytes once.
    pub fn get<T>(&self, read: impl FnOnce(&[u8]) -> T) -> Option<Result<T, String>> {
        match self.state.load(Ordering::Acquire) {
            PENDING => return None,
            MAPPED => {}
            _ => return Some(Err("the readback failed".into())),
        }
        let out = match self.buffer.get_mapped_range(..) {
            Ok(bytes) => read(&bytes),
            Err(e) => return Some(Err(format!("{e:?}"))),
        };
        self.buffer.unmap();
        self.state.store(FAILED, Ordering::Release);
        Some(Ok(out))
    }
}

/// Pieces of one job that can be timed.
const MARKS: u32 = 256;
/// GPU clock, on devices made with `Features::TIMESTAMP_QUERY`.
pub struct Clock {
    set: QuerySet,
    resolve: Buffer,
    period: f32,
}
impl Clock {
    pub fn new(dev: &Device, queue: &Queue) -> Option<Clock> {
        dev.features().contains(Features::TIMESTAMP_QUERY).then(|| Clock {
            set: dev.create_query_set(&QuerySetDescriptor {
                label: Some("clock"),
                ty: QueryType::Timestamp,
                count: MARKS * 2,
            }),
            resolve: dev.create_buffer(&BufferDescriptor {
                label: Some("clock"),
                size: u64::from(MARKS) * 16,
                usage: BufferUsages::QUERY_RESOLVE | BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            }),
            period: queue.get_timestamp_period(),
        })
    }
    /// Times piece `number`, from its `first` render pass to its `last`.
    pub fn mark(&self, number: u32, first: bool, last: bool) -> Option<RenderPassTimestampWrites<'_>> {
        (number < MARKS && (first || last)).then(|| RenderPassTimestampWrites {
            query_set: &self.set,
            beginning_of_pass_write_index: first.then_some(number * 2),
            end_of_pass_write_index: last.then_some(number * 2 + 1),
        })
    }
    pub fn read(&self, dev: &Device, encoder: &mut CommandEncoder, names: &[&'static str]) -> TimeRead {
        let count = (names.len() as u32).min(MARKS);
        let size = u64::from(count) * 16;
        encoder.resolve_query_set(&self.set, 0..count * 2, &self.resolve, 0);
        let buffer = Readback::make(dev, size);
        encoder.copy_buffer_to_buffer(&self.resolve, 0, &buffer, 0, size);
        TimeRead { read: Readback::new(buffer), names: names[..count as usize].to_vec(), period: self.period }
    }
}
/// GPU time of each piece of a job, on its way back.
pub struct TimeRead {
    pub(super) read: Readback,
    names: Vec<&'static str>,
    period: f32,
}
impl TimeRead {
    /// Pass name and milliseconds of every piece, in the order of [`super::Job::pieces`]. `None`
    /// while it is on its way.
    pub fn get(&self) -> Option<Result<Vec<(&'static str, f32)>, String>> {
        self.read.get(|bytes| {
            let tick = |i: usize| u64::from_le_bytes(bytes[i * 8..][..8].try_into().unwrap());
            let time = |i: usize| tick(i * 2 + 1).saturating_sub(tick(i * 2)) as f32 * self.period * 1e-6;
            self.names.iter().enumerate().map(|(i, n)| (*n, time(i))).collect()
        })
    }
}
