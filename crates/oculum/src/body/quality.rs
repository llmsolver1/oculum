//! Sizes of the stage, and what the atlas view is doing. How well a picture is drawn is decided
//! in the worker, from measured times (see `plan` and `cost`).
//!
//! Pure functions, tested natively.
// Only the browser build renders; native builds compile this for the tests.
#![cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]

use super::wire::Detail;

/// Shaded megapixels of the best single picture of the atlas.
const BUDGET_MP: f32 = 6.0;
const BUDGET_MP_HANDHELD: f32 = 2.4;
/// The largest texture side a frame may use (WebGPU's default limit).
pub(crate) const MAX_SIDE: u32 = 8192;

/// The stage in device pixels, for `w` x `h` points: past the limits of the detail a sharper
/// picture is not worth its time.
pub(crate) fn stage_size([w, h]: [f32; 2], density: f32, handheld: bool, detail: Detail) -> [u32; 2] {
    let finite = |v: f32| if v.is_finite() && v > 0. { v } else { 1. };
    let (w, h) = (finite(w), finite(h));
    let density = finite(density).clamp(1., detail.density()).min((detail.pixels(handheld) / (w * h)).sqrt());
    [w, h].map(|v| (v * density).round().clamp(1., MAX_SIDE as f32) as u32)
}

/// Shaded size for a delivered frame at `supersample`, clamped to the texture limit.
pub(crate) fn shaded(width: u32, height: u32, supersample: f32, max_side: u32) -> (u32, u32) {
    let ss = clamp_supersample(supersample);
    let side = |v: u32| ((v as f32 * ss).round() as u32).clamp(1, max_side.max(1));
    (side(width), side(height))
}

/// Supersample a job may request: rail previews use 3x, stage frames at most 2x.
pub(crate) fn clamp_supersample(ss: f32) -> f32 {
    if ss.is_finite() {
        ss.clamp(1.0, 3.0)
    } else {
        1.0
    }
}

/// Ceiling for this device, in shaded megapixels.
pub(crate) fn budget_ceiling(handheld: bool) -> f32 {
    if handheld { BUDGET_MP_HANDHELD } else { BUDGET_MP }
}

/// Blur behind panels. The stage is another canvas, which Rune cannot blur: over it a panel is
/// an opaque tint.
pub(crate) fn blur(radius: f32) -> f32 {
    #[cfg(target_arch = "wasm32")]
    if super::link::visible_stage() {
        return 0.;
    }
    radius
}

/// Whether the interface is animating: it has drawn several frames in a row just now.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Busy {
    last: f64,
    run: u32,
}
impl Busy {
    /// The interface drew a frame at `now` (ms).
    pub(crate) fn drew(&mut self, now: f64) {
        self.run = if now - self.last < 60. { self.run + 1 } else { 0 };
        self.last = now;
    }
    pub(crate) fn is(self, now: f64) -> bool {
        self.run >= 3 && now - self.last < 60.
    }
}
#[cfg(target_arch = "wasm32")]
thread_local! {
    static BUSY: std::cell::Cell<Busy> = const { std::cell::Cell::new(Busy { last: 0., run: 0 }) };
}
#[cfg(target_arch = "wasm32")]
pub(crate) fn drew() {
    let mut busy = BUSY.get();
    busy.drew(crate::perf::now());
    BUSY.set(busy);
}
/// The interface moves because of something that the reader did. It also draws frames while the
/// view turns or a guide plays, for the labels: those must not take time from the picture.
/// `view`: the view moves, by the reader's hand or by itself.
#[cfg(target_arch = "wasm32")]
pub(super) fn busy(view: bool) -> bool {
    !view && crate::perf::input_age() < 700. && BUSY.get().is(crate::perf::now())
}

/// What the body view is doing, derived once per frame and shared by rendering, the
/// breathing clock and the contact-shadow quality switch.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Mode {
    /// Orbit, pan, wheel/pinch burst or camera flight in progress.
    pub moving: bool,
    /// The breathing/cardiac clock advances (and keeps redrawing).
    pub clock: bool,
}

/// Inputs of [`mode`], kept free of `Body` so it is testable on its own.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ModeInput {
    pub dragging: bool,
    pub flight: bool,
    pub now_ms: i64,
    pub moving_until_ms: i64,
    /// A section plane is active.
    pub sectioned: bool,
    pub paused: bool,
    /// A study sub-workspace, quiz or compare overlay owns the stage.
    pub subworkspace: bool,
    /// Review (QA) builds hold the clock so frame keys settle.
    pub review: bool,
}

pub(crate) fn mode(i: ModeInput) -> Mode {
    Mode {
        moving: i.dragging || i.flight || i.now_ms < i.moving_until_ms,
        clock: !i.sectioned && !i.paused && !i.subworkspace && !i.review,
    }
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_stage_follows_device_pixels_up_to_the_cap() {
        let stage_size = |size, density, handheld| super::stage_size(size, density, handheld, Detail::default());
        assert_eq!(stage_size([1018., 785.], 1., false), [1018, 785], "one texel per device pixel");
        assert_eq!(stage_size([800., 600.], 2., false), [1600, 1200]);
        assert_eq!(stage_size([390., 844.], 3., true), [780, 1688], "never above twice the points");
        let [w, h] = stage_size([1920., 1080.], 2., false);
        assert!((w * h) as f32 <= 3_200_000. * 1.01 && (w as f32 / h as f32 - 16. / 9.).abs() < 0.01);
        assert_eq!(super::stage_size([800., 600.], 2., false, Detail::new(0.)), [800, 600], "faster: one for each point");
        for (w, h, density) in [(0., 0., 1.), (f32::NAN, 10., f32::NAN), (1e6, 1e6, 1.), (5., 5., 0.)] {
            let [a, b] = stage_size([w, h], density, false);
            assert!((1..=MAX_SIDE).contains(&a) && (1..=MAX_SIDE).contains(&b));
        }
    }

    #[test]
    fn a_few_frames_in_a_row_make_the_interface_busy() {
        let mut busy = Busy::default();
        for i in 0..3 {
            busy.drew(1_000. + 16. * i as f64);
        }
        assert!(!busy.is(1_040.), "a click draws a frame or two");
        busy.drew(1_048.);
        assert!(busy.is(1_050.) && !busy.is(1_200.));
        busy.drew(2_000.);
        assert!(!busy.is(2_001.));
    }

    #[test]
    fn unpadded_size_math_matches_shaded() {
        assert_eq!(shaded(100, 50, 2.0, MAX_SIDE), (200, 100));
        assert_eq!(shaded(100, 50, f32::NAN, MAX_SIDE), (100, 50));
        assert_eq!(shaded(5000, 10, 3.0, MAX_SIDE), (MAX_SIDE, 30));
    }

    #[test]
    fn mode_is_shared_by_render_and_clock() {
        let base = ModeInput {
            now_ms: 1000,
            ..Default::default()
        };
        assert_eq!(
            mode(base),
            Mode {
                moving: false,
                clock: true
            }
        );
        assert!(
            mode(ModeInput {
                moving_until_ms: 1100,
                ..base
            })
            .moving
        );
        assert!(
            !mode(ModeInput {
                moving_until_ms: 900,
                ..base
            })
            .moving
        );
        assert!(
            !mode(ModeInput {
                subworkspace: true,
                ..base
            })
            .clock
        );
        assert!(
            !mode(ModeInput {
                review: true,
                ..base
            })
            .clock
        );
        assert!(
            !mode(ModeInput {
                sectioned: true,
                ..base
            })
            .clock
        );
    }

    #[test]
    fn idle_pulse_cannot_restart_a_camera_draft() {
        for paused in [true, false] {
            for now_ms in [50, 149, 150, 151, 1_000, 20_000] {
                let state = mode(ModeInput {
                    paused,
                    now_ms,
                    moving_until_ms: 150,
                    ..Default::default()
                });
                assert_eq!(state.moving, now_ms < 150);
                assert_eq!(state.clock, !paused);
            }
        }
    }
}
