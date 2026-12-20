//! Simulation borrows the atlas pipelines instead of compiling the same
//! large WGSL sources again on Rune's presentation device.
use super::*;

#[derive(Default)]
struct Playback {
    pending: Option<(usize, usize)>,
    shown: Option<(usize, Scene)>,
    image: Pixels,
    failed: Option<usize>,
}
thread_local! {
    static FILM:RefCell<Playback>=RefCell::new(Playback::default());
}

pub(super) fn busy(lane: usize) -> bool {
    FILM.with_borrow(|f| f.pending.is_some_and(|(l, _)| l == lane))
}

pub(super) fn poll(active: bool, tx: &mut Tx) -> bool {
    FILM.with_borrow_mut(|f| {
        let Some((lane, chapter)) = f.pending else {
            return false;
        };
        let Some(result) = READY.with(|r| r[lane].take()) else {
            tx.wake_after(Duration::from_millis(16));
            return false;
        };
        f.pending = None;
        if active {
            match result {
                Ok(Some(mut frame)) => {
                    for pixel in frame.rgba.chunks_exact_mut(4) {
                        pixel[3] = 255;
                    }
                    f.image.set(frame.w, frame.h, frame.rgba);
                    f.shown = Some((chapter, frame.scene));
                    crate::perf::mark("simulation-frame", crate::perf::now() - frame.started);
                }
                Err(error) => {
                    f.failed = Some(chapter);
                    web_sys::console::warn_1(&error.into());
                }
                _ => {}
            }
        }
        true
    })
}

pub(crate) fn surface(
    chapter: usize,
    mut params: [f32; 36],
    cells: bool,
    playing: bool,
    w: f32,
    h: f32,
) -> (El, ShaderStatus) {
    if !playing {
        params[if cells { 13 } else { 18 }] = 1.;
    }
    let camera = if cells {
        CameraPreset::Section
    } else if params[9] == 1. {
        CameraPreset::Fundus
    } else {
        CameraPreset::Pathway
    };
    let scene = Scene {
        camera,
        params,
        w: w.ceil() as u32,
        h: h.ceil() as u32,
    };
    let quality = if cells {
        Quality::Cells
    } else if playing {
        Quality::Moving
    } else {
        Quality::Still
    };
    let lane = quality.lane();
    let free = if cells {
        !retina::busy()
    } else {
        VIEW.with_borrow(|v| !v.busy[lane])
    };
    FILM.with_borrow_mut(|f| {
        let layer = el().absolute(0., 0.).size(w, h);
        if f.failed == Some(chapter) {
            return (layer, ShaderStatus::Failed);
        }
        f.failed = None;
        let exact = f.shown == Some((chapter, scene));
        if !exact && free && f.pending.is_none() {
            let budget = if !playing {
                1_500_000.
            } else if cells {
                320_000.
            } else if camera == CameraPreset::Fundus {
                360_000.
            } else {
                105_000.
            };
            let scale = (budget / (w * h).max(1.)).sqrt().min(1.);
            f.pending = Some((lane, chapter));
            worker::submit(Frame {
                scene,
                quality,
                w: (w * scale).ceil() as u32,
                h: (h * scale).ceil() as u32,
                rgba: Vec::new(),
                started: 0.,
                strip: 32768.,
            });
        }
        // Never show a different film or the frame before a seek. While
        // playing, allow a single in-flight frame of camera motion.
        let nearby = playing
            && f.shown.is_some_and(|(key, old)| {
                key == chapter
                    && old.w == scene.w
                    && old.h == scene.h
                    && (0.0..=0.25).contains(&(params[1] - old.params[1]))
            });
        if exact || nearby {
            (layer.pixels(&f.image), ShaderStatus::Ready)
        } else {
            (layer, ShaderStatus::Pending)
        }
    })
}
