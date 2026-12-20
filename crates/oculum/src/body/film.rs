//! A single bounded film per movement/camera. The normal renderer and its
//! picking plane are sampled together, so anatomy remains clickable on pause.
use super::*;
use std::cell::RefCell;

struct Sample {
    color: Vec<u8>,
    ids: Vec<u8>,
}

struct Film {
    base: gpu::Job,
    motion: muscles::Explorer,
    samples: Vec<Sample>,
    count: usize,
    bytes: usize,
    stride: usize,
    cursor: usize,
    waiting: Option<u64>,
    last: Option<(usize, Option<usize>, [usize; 2])>,
    live: bool,
}

thread_local! {static FILM:RefCell<Option<Film>>=const{RefCell::new(None)};}
impl Film {
    fn ready(&self) -> bool {
        self.cursor >= self.count
    }
    fn cyclic(&self) -> bool {
        self.motion.motion.is_some_and(|i| i < 6)
    }
    fn next(&mut self) {
        if self.ready() || self.live || self.waiting.is_some() || !gpu::idle() {
            return;
        }
        let mut job = self.base.clone();
        let steps = if self.cyclic() {
            self.count
        } else {
            self.count - 1
        };
        self.motion.progress = self.cursor as f32 / steps as f32;
        job.view[16..20].copy_from_slice(&self.motion.uniform());
        job.key = job.key.rotate_left(11) ^ (self.cursor as u64 + 1);
        self.waiting = Some(job.key);
        gpu::submit(job);
    }
}

pub(super) fn clear() {
    FILM.with_borrow_mut(|f| *f = None);
}
pub(super) fn current(key: u64) -> bool {
    FILM.with_borrow_mut(|f| {
        let Some(f) = f.as_mut().filter(|f| f.base.key == key) else {
            return false;
        };
        f.next();
        true
    })
}
pub(super) fn start(b: &Body, base: gpu::Job) {
    let mut film = Film {
        base,
        motion: b.muscle.clone(),
        samples: vec![],
        count: match b.muscle.motion {
            Some(0 | 1) => 48,
            Some(2) => 60,
            Some(3..=5) => 96,
            _ => 97,
        },
        bytes: 0,
        stride: 1,
        cursor: 0,
        waiting: None,
        last: None,
        live: false,
    };
    film.next();
    FILM.with_borrow_mut(|f| *f = Some(film));
}
pub(super) fn capture(frame: &gpu::Frame) -> bool {
    FILM.with_borrow_mut(|slot| {
        let Some(f) = slot.as_mut().filter(|f| f.waiting == Some(frame.key)) else {
            return false;
        };
        f.waiting = None;
        let sample = Sample {
            color: lz4_flex::block::compress(&frame.rgba),
            ids: lz4_flex::block::compress(&frame.ids),
        };
        f.bytes += sample.color.len() + sample.ids.len();
        f.samples.push(sample);
        f.cursor += f.stride;
        // Decimate time rather than blurring individual frames. The counts
        // are multiples of four, with an extra end pose for reversible joints.
        let cap = if f.base.stage[0] < 690. { 56 } else { 112 } * 1024 * 1024;
        while f.bytes > cap && f.stride < 4 {
            f.stride *= 2;
            let mut index = 0;
            f.samples.retain(|_| {
                index += 1;
                index % 2 == 1
            });
            f.bytes = f.samples.iter().map(|s| s.color.len() + s.ids.len()).sum();
            f.cursor = f.samples.len() * f.stride;
        }
        if f.bytes > cap {
            f.samples.clear();
            f.live = true;
        } else {
            // Chain on GPU completion, not the browser's animation timer.
            f.next();
        }
        true
    })
}
pub(super) fn progress() -> Option<(usize, usize)> {
    FILM.with_borrow(|slot| {
        let f = slot.as_ref()?;
        (!f.ready() && !f.live).then_some((f.samples.len(), f.count.div_ceil(f.stride)))
    })
}
pub(super) fn live() -> bool {
    FILM.with_borrow(|slot| slot.as_ref().is_some_and(|f| f.live))
}
pub(super) fn present(b: &mut Body, tx: &mut Tx) -> bool {
    FILM.with_borrow_mut(|slot| {
        let Some(f) = slot
            .as_mut()
            .filter(|f| !f.live && f.motion.motion == b.muscle.motion)
        else {
            return false;
        };
        if !f.ready() {
            tx.wake_after(std::time::Duration::from_millis(50));
        }
        if f.samples.is_empty() {
            return false;
        }
        let n = f.samples.len();
        let i = if !f.ready() {
            0
        } else if f.cyclic() {
            (b.muscle.progress * n as f32).round() as usize % n
        } else {
            (b.muscle.progress * (n - 1) as f32).round() as usize
        };
        let key = (i, b.hover, b.muscle.focus_phases());
        if f.last == Some(key) {
            return false;
        }
        f.last = Some(key);
        let sample = &f.samples[i];
        let (w, h) = (f.base.width, f.base.height);
        let bytes = (w * h * 4) as usize;
        let Ok(mut color) = lz4_flex::block::decompress(&sample.color, bytes) else {
            f.live = true;
            return true;
        };
        b.ids.resize(bytes, 0);
        if lz4_flex::block::decompress_into(&sample.ids, &mut b.ids).is_err() {
            f.live = true;
            return true;
        }
        muscles::highlight(b, &mut color, &b.ids);
        if let Some(id) = b.hover {
            let target = ((id + 1) as u32).to_le_bytes();
            for (p, hit) in color.chunks_exact_mut(4).zip(b.ids.chunks_exact(4)) {
                if hit == target {
                    p[0] = p[0].saturating_add(48);
                    p[1] = p[1].saturating_add(34);
                }
            }
        }
        b.size = [w, h];
        b.presented_view = f.base.view_key;
        b.stage = f.base.stage;
        b.pixels.set(w, h, color);
        b.key = 0;
        true
    })
}
