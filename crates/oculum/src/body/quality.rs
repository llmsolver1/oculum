//! Body frame resolution policy: how many pixels a frame delivers to the screen and how
//! many it shades. Moving views (orbit, pan, zoom, camera flights) get a coarse single-sample
//! frame so they stay instant; settled views are supersampled and filtered on the GPU so
//! silhouettes and sub-pixel vessels stay smooth while the body breathes.
//!
//! Pure functions, so the policy is unit-tested natively; `body::render` and `body::gpu`
//! apply it in the browser.
// Only the browser build renders; native builds compile this for the tests.
#![cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]

/// The reference atlas caps its pixel ratio at 2 ("high" quality).
const MAX_DENSITY: f32 = 2.0;
/// Delivered pixels are read back and re-uploaded every frame, so they are capped.
const SETTLED_PIXELS: f32 = 3_200_000.;
const SETTLED_PIXELS_HANDHELD: f32 = 1_600_000.;
const MOVING_PIXELS: f32 = 600_000.;
const MOVIE_PIXELS: f32 = 1_500_000.;
/// Shaded megapixels per settled frame, with or without tissue motion.
pub(crate) const MAX_BUDGET_MP: f32 = 6.0;
pub(crate) const MAX_BUDGET_MP_HANDHELD: f32 = 2.4;
const MAX_SUPERSAMPLE: f32 = 2.0;
/// Supersample steps: the frame key changes only when quality really changes.
const SUPERSAMPLE_STEPS: f32 = 8.0;
/// The largest texture side a frame may use (WebGPU's default limit).
pub(crate) const MAX_SIDE: u32 = 8192;

/// What the body view is doing this frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Activity {
    /// Orbit, pan, wheel or pinch zoom, or a camera flight.
    Moving,
    /// Pre-rendering a cached movement film.
    Movie,
    /// Camera at rest. The tissue clock is independent of the sampling plan.
    Settled,
}

/// The device the frame is for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Screen {
    /// Device pixels per logical point.
    pub scale: f32,
    pub handheld: bool,
}

/// Size of one body frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Plan {
    /// Delivered frame in pixels.
    pub width: u32,
    pub height: u32,
    /// Shading supersample per axis (1 = shade at the delivered size).
    pub supersample: f32,
}

#[cfg(test)]
impl Plan {
    /// Shaded size, clamped to the texture limit.
    pub(crate) fn shaded(&self, max_side: u32) -> (u32, u32) {
        shaded(self.width, self.height, self.supersample, max_side)
    }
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
    if handheld {
        MAX_BUDGET_MP_HANDHELD
    } else {
        MAX_BUDGET_MP
    }
}

/// Exploration quality follows the camera. Tissue animation is independent:
/// even a beating heart gets four subpixel samples once the camera settles.
/// Rune's raster layer takes logical pixels and multiplies both axes by DPR.
pub(crate) fn exploration(moving: bool, density: f32) -> (f32, f32) {
    let dpr = density.max(1.);
    if moving {
        (-1., 260_000. / (dpr * dpr))
    } else {
        (1., 8_294_400. / (dpr * dpr))
    }
}

/// One scale change after a missed frame; recover one step only after a
/// sustained run with headroom. Sample the whole display path and the separate
/// mesh readback queue. A long idle interval is not a slow animation frame.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Pace {
    pub tier: u8,
    fast: u8,
}

impl Pace {
    pub fn observe(&mut self, ms: f64) {
        if !ms.is_finite() || ms < 4. {
            return;
        }
        if ms > 45. {
            self.fast = 0;
            // Reserve the smallest preview for sustained stalls. One
            // expensive pipeline compile alone must not select it.
            if self.tier >= 4 {
                if ms > 145. {
                    self.tier = 5;
                }
            } else {
                self.tier = (self.tier + if ms > 100. { 2 } else { 1 }).min(4);
            }
        } else if ms <= 35. {
            self.fast += 1;
            if self.fast >= 12 {
                self.tier = self.tier.saturating_sub(1);
                self.fast = 0;
            }
        } else {
            self.fast = 0;
        }
    }

    pub fn moving_pixels(self) -> f32 {
        [600_000., 390_000., 230_000., 125_000., 68_000., 36_000.][self.tier as usize]
    }

    pub fn cap_mesh(self, plan: &mut Plan, moving: bool) {
        if !moving {
            return;
        }
        let pixels = (plan.width * plan.height) as f32;
        let cap = self.moving_pixels();
        if pixels > cap {
            let factor = (cap / pixels).sqrt();
            plan.width = (plan.width as f32 * factor).round().max(1.) as u32;
            plan.height = (plan.height as f32 * factor).round().max(1.) as u32;
        }
    }

    pub fn scene(self, moving: bool, density: f32) -> (f32, f32) {
        let dpr2 = density.max(1.).powi(2);
        if moving {
            let budget =
                [260_000., 172_000., 103_000., 54_000., 26_000., 14_400.][self.tier as usize];
            return (if self.tier >= 3 { -2. } else { -1. }, budget / dpr2);
        }
        // The animation clock may change how often we draw, never the
        // resolution or sample count of a settled camera.
        exploration(false, density)
    }

    fn presented(&mut self, elapsed: f64, scheduled: f64) {
        if !elapsed.is_finite() || elapsed < 4. {
            return;
        }
        // A long gap is an idle or on-demand redraw (closed sheet, paused view,
        // background tab, first click after inactivity), not a slow render frame.
        // Observe only consecutive frames while an animation/motion stream is due.
        if elapsed >= 500. || (scheduled <= 0. && elapsed > 120.) {
            self.fast = 0;
            return;
        }
        let expected = if scheduled > 0. { scheduled } else { 16. };
        self.observe((elapsed - (expected - 16.).max(0.)).max(4.));
    }
}

#[cfg(target_arch = "wasm32")]
mod measured {
    use super::*;
    use std::cell::Cell;
    thread_local! {
        static DISPLAY: Cell<Pace> = Cell::default();
        static MESH: Cell<Pace> = Cell::default();
        static LAST: Cell<f64> = const {Cell::new(0.)};
        static ACTIVE: Cell<bool> = const {Cell::new(false)};
        static SCHEDULED: Cell<f64> = const {Cell::new(0.)};
    }

    pub(in crate::body) fn cost(mesh: bool, active: bool) -> Pace {
        ACTIVE.set(active);
        let mut pace = DISPLAY.get();
        if mesh {
            pace.tier = pace.tier.max(MESH.get().tier);
        } else if MESH.get().tier == 5 {
            pace.tier = pace.tier.max(3);
        }
        pace
    }

    pub(in crate::body) fn congested() -> bool {
        DISPLAY.get().tier >= 3 || MESH.get().tier >= 4 || super::super::gpu::software()
    }

    /// Whether automatic animation may run at all. Guide scenes use their own
    /// worker frame observer (`zoom::tiles::animation_ok`); do not freeze them
    /// from a stale body presentation tier.
    pub(crate) fn animation_ok() -> bool {
        !super::super::gpu::software()
    }

    /// Slow presentation measured by the window fallback, used to pause guide
    /// animation when no scene worker observer is available.
    pub(crate) fn presentation_slow() -> bool {
        DISPLAY.get().tier >= 3
    }

    pub(in crate::body) fn interval_ms(mesh: bool) -> u64 {
        let tier = if mesh {
            DISPLAY.get().tier.max(MESH.get().tier)
        } else {
            DISPLAY.get().tier
        };
        // Software WebGPU shares the CPU with the whole UI: cap animation at a
        // ~6 fps cadence (the slowest tier) rather than a 2 s freeze, while
        // coalescing jobs so a slow frame never floods the queue.
        let mut ms = [16, 20, 33, 50, 83, 166][tier as usize];
        if super::super::gpu::software() { ms = ms.max(166); }
        SCHEDULED.set(ms as f64);
        ms
    }

    pub(crate) fn presented(now: f64) {
        let before = LAST.replace(if ACTIVE.replace(false) { now } else { 0. });
        let ms = now - before;
        let scheduled = SCHEDULED.replace(0.);
        if before > 0. {
            let mut pace = DISPLAY.get();
            pace.presented(ms, scheduled);
            DISPLAY.set(pace);
        }
    }

    pub(in crate::body) fn mesh_frame(ms: f64) {
        let mut pace = MESH.get();
        pace.observe(ms);
        MESH.set(pace);
        crate::perf::mark("mesh-pressure", pace.tier as f64);
    }
}

#[cfg(target_arch = "wasm32")]
pub(crate) use measured::presented;
#[cfg(target_arch = "wasm32")]
pub(super) use measured::{congested, cost, interval_ms, mesh_frame};
#[cfg(target_arch = "wasm32")]
pub(crate) use measured::animation_ok;
#[cfg(target_arch = "wasm32")]
pub(crate) use measured::presentation_slow;
/// Blur needs intermediate textures for every translucent control. Under
/// pressure use the opaque panel colour and leave room for the next input.
pub(crate) fn blur(radius: f32) -> f32 {
    #[cfg(target_arch = "wasm32")]
    if congested() {
        return 0.;
    }
    radius
}
#[cfg(target_arch = "wasm32")]
pub(super) fn yield_to_input() -> bool {
    congested() && crate::perf::input_age() < 55.
}
#[cfg(not(target_arch = "wasm32"))]
pub(super) fn cost(_: bool, _: bool) -> Pace {
    Pace::default()
}
#[cfg(not(target_arch = "wasm32"))]
pub(super) fn interval_ms(_: bool) -> u64 {
    16
}
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn animation_ok() -> bool { true }

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn presentation_slow() -> bool { false }

/// Delivered pixel ceiling for a genuine software WebGPU adapter (SwiftShader,
/// llvmpipe/WARP fallback). Hardware GPUs never take this path.
pub(crate) const SOFTWARE_PIXELS: f32 = 120_000.;

/// Keep software-adapter body frames usable without ever lowering hardware quality.
pub(crate) fn cap_software(plan: &mut Plan, software: bool) {
    if !software {
        return;
    }
    plan.supersample = 1.0;
    let pixels = (plan.width * plan.height) as f32;
    if pixels > SOFTWARE_PIXELS {
        let factor = (SOFTWARE_PIXELS / pixels).sqrt();
        plan.width = (plan.width as f32 * factor).round().max(1.) as u32;
        plan.height = (plan.height as f32 * factor).round().max(1.) as u32;
    }
}

/// Plans the frame for a `w` x `h` point stage.
pub(crate) fn plan(w: f32, h: f32, screen: Screen, activity: Activity) -> Plan {
    let finite = |v: f32, fallback: f32| if v.is_finite() && v > 0. { v } else { fallback };
    let (w, h) = (finite(w, 1.), finite(h, 1.));
    let density = finite(screen.scale, 1.).clamp(1.0, MAX_DENSITY);
    let device = w * h * density * density;
    // Points to delivered pixels, never above the density and within a pixel cap.
    let fit = |pixels: f32| (pixels / device).sqrt().min(1.0) * density;
    let (factor, supersample) = match activity {
        Activity::Moving => (fit(MOVING_PIXELS).min(0.5 * density), 1.0),
        Activity::Movie => {
            let f = fit(MOVIE_PIXELS);
            (f, (3_400_000. / (w * h * f * f)).sqrt().clamp(1.0, 1.5))
        }
        Activity::Settled => {
            let f = fit(if screen.handheld {
                SETTLED_PIXELS_HANDHELD
            } else {
                SETTLED_PIXELS
            });
            let budget = budget_ceiling(screen.handheld);
            let pixels = w * h * f * f;
            let ss = (budget * 1e6 / pixels).sqrt().clamp(1., MAX_SUPERSAMPLE);
            (f, (ss * SUPERSAMPLE_STEPS).floor() / SUPERSAMPLE_STEPS)
        }
    };
    let side = |v: f32| (v * factor).round().clamp(1.0, 4096.0) as u32;
    Plan {
        width: side(w),
        height: side(h),
        supersample,
    }
}

/// What the body view is doing, derived once per frame and shared by rendering, the
/// breathing clock, films and the contact-shadow quality switch.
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

    const DESKTOP: Screen = Screen {
        scale: 1.,
        handheld: false,
    };

    #[test]
    fn overload_drops_work_quickly_and_pause_always_refines() {
        let mut pace = Pace::default();
        let high = pace.scene(true, 2.).1;
        for ms in [140., 115.] {
            pace.observe(ms);
        }
        assert_eq!(pace.tier, 4);
        assert!(pace.scene(true, 2.).1 < high / 5.);
        assert_eq!(pace.scene(false, 2.), exploration(false, 2.));
        let mut frame = plan(1280., 800., DESKTOP, Activity::Moving);
        pace.cap_mesh(&mut frame, true);
        assert!(frame.width * frame.height <= 69_000);
        for _ in 0..11 {
            pace.observe(16.7);
        }
        assert_eq!(pace.tier, 4);
        for _ in 0..37 {
            pace.observe(16.7);
        }
        assert_eq!(pace.tier, 0);
        assert_eq!(pace.scene(true, 2.).1, high);
        for _ in 0..3 {
            pace.observe(380.);
        }
        assert_eq!(pace.tier, 5);
        assert_eq!(pace.scene(false, 1.), exploration(false, 1.));
        for _ in 0..12 {
            pace.presented(104., 96.);
        }
        assert_eq!(
            pace.tier, 4,
            "scheduled waits must not trap a device at low quality"
        );
        pace.presented(1000., 16.);
        assert_eq!(pace.tier, 4, "ignore background timer throttling");
    }

    #[test]
    fn idle_gaps_do_not_poison_the_frame_observer() {
        let mut pace = Pace::default();
        // A click after reading or pausing for seconds must not look like a 2 s frame.
        pace.presented(120., 33.);
        let after_slow = pace.tier;
        assert!(after_slow > 0, "a genuinely late scheduled frame still lowers quality");
        let mut idle = Pace::default();
        for gap in [600., 1200., 2000., 4000.] {
            idle.presented(gap, 33.);
        }
        idle.presented(300., 0.);
        assert_eq!(idle.tier, 0, "idle/on-demand gaps are not slow animation frames");
    }

    #[test]
    fn software_cap_is_bounded_and_never_touches_hardware() {
        for activity in [Activity::Moving, Activity::Settled] {
            let normal = plan(900., 650., DESKTOP, activity);
            let mut hardware = normal;
            cap_software(&mut hardware, false);
            assert_eq!(hardware, normal, "hardware plans stay unchanged");
            let mut software = plan(900., 650., DESKTOP, activity);
            cap_software(&mut software, true);
            assert_eq!(software.supersample, 1.0);
            assert!(software.width * software.height <= SOFTWARE_PIXELS as u32 + 1024);
            let aspect_in = 900. / 650.;
            let aspect_out = software.width as f32 / software.height as f32;
            assert!((aspect_in - aspect_out).abs() < 0.02, "aspect preserved");
        }
    }

    #[test]
    fn tissue_load_cannot_reduce_settled_quality() {
        for tier in 0..=5 {
            let pace = Pace { tier, fast: 0 };
            for (w, h, dpr) in [(1280., 800., 1.), (390., 844., 3.), (1920., 1080., 2.)] {
                assert_eq!(pace.scene(false, dpr), exploration(false, dpr));
                let screen = Screen {
                    scale: dpr,
                    handheld: w < 760.,
                };
                let mut live = plan(w, h, screen, Activity::Settled);
                pace.cap_mesh(&mut live, false);
                assert_eq!(live, plan(w, h, screen, Activity::Settled));
                assert!(live.supersample > 1.);
            }
        }
    }

    #[test]
    fn exploration_returns_to_device_pixels_with_antialiasing_after_interaction() {
        for (w, h, dpr) in [(1280., 800., 1.), (390., 844., 3.), (1920., 1080., 2.)] {
            let (draft, small) = exploration(true, dpr);
            let (still, sharp) = exploration(false, dpr);
            assert!(draft < 0. && small < w * h);
            assert!(still > 0.5 && sharp >= w * h);
        }
    }

    #[test]
    fn settled_desktop_frame_is_pixel_exact_and_supersampled() {
        let p = plan(1018., 785., DESKTOP, Activity::Settled);
        assert_eq!(
            (p.width, p.height),
            (1018, 785),
            "one texel per device pixel"
        );
        assert_eq!(p.supersample, 2.0);
        assert_eq!(p.shaded(MAX_SIDE), (2036, 1570));
    }

    #[test]
    fn hidpi_follows_device_pixels_up_to_the_cap() {
        let retina = Screen {
            scale: 2.,
            ..DESKTOP
        };
        let p = plan(800., 600., retina, Activity::Settled);
        assert_eq!((p.width, p.height), (1600, 1200));
        assert!(p.supersample >= 1.25);
        // A large HiDPI screen is capped in delivered pixels, keeping the aspect.
        let p = plan(1920., 1080., retina, Activity::Settled);
        assert!(p.width as f32 * p.height as f32 <= SETTLED_PIXELS * 1.01);
        let aspect = p.width as f32 / p.height as f32;
        assert!((aspect - 1920. / 1080.).abs() < 0.01);
        // Above 2x the frame stays at 2x.
        let p = plan(
            390.,
            844.,
            Screen {
                scale: 3.,
                handheld: true,
            },
            Activity::Settled,
        );
        assert!(p.width <= 780);
    }

    #[test]
    fn moving_frames_are_coarse_and_single_sampled() {
        let p = plan(1018., 785., DESKTOP, Activity::Moving);
        assert_eq!(p.supersample, 1.0);
        assert!(p.width <= 509 && p.height <= 393, "{p:?}");
        assert!(p.width as f32 * p.height as f32 <= MOVING_PIXELS * 1.01);
    }

    #[test]
    fn supersampling_is_quantised_and_respects_the_ceiling() {
        let shaded_mp = |scale: f32| {
            let p = plan(1280., 800., Screen { scale, ..DESKTOP }, Activity::Settled);
            assert_eq!((p.supersample * 8.).fract(), 0.0);
            let (w, h) = p.shaded(MAX_SIDE);
            (w * h) as f32 / 1e6
        };
        let mut previous = shaded_mp(1.0);
        for k in 1..=40 {
            let now = shaded_mp(1.0 + k as f32 * 0.025);
            assert!(now <= MAX_BUDGET_MP * 1.02, "ceiling at step {k}: {now}");
            // Quantisation allows one supersample step (1/8) of change, never a jump.
            assert!(
                (now - previous).abs() < 0.45 * now.max(previous),
                "jump at step {k}: {previous} -> {now}"
            );
            previous = now;
        }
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
    fn unpadded_size_math_matches_shaded() {
        assert_eq!(shaded(100, 50, 2.0, MAX_SIDE), (200, 100));
        assert_eq!(shaded(100, 50, f32::NAN, MAX_SIDE), (100, 50));
        assert_eq!(shaded(5000, 10, 3.0, MAX_SIDE), (MAX_SIDE, 30));
    }

    #[test]
    fn degenerate_sizes_and_scales_stay_valid() {
        for (w, h, scale) in [
            (0., 0., 1.),
            (f32::NAN, 10., f32::NAN),
            (1e6, 1e6, 1.),
            (5., 5., 0.),
        ] {
            let p = plan(w, h, Screen { scale, ..DESKTOP }, Activity::Settled);
            assert!(p.width >= 1 && p.height >= 1 && p.width <= 4096 && p.height <= 4096);
            let (sw, sh) = p.shaded(MAX_SIDE);
            assert!(sw <= MAX_SIDE && sh <= MAX_SIDE);
            assert!(p.supersample.is_finite());
        }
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
                for tier in 0..=5 {
                    let q = Pace { tier, fast: 0 }.scene(state.moving, 1.);
                    assert_eq!(q.0 > 0.5, now_ms >= 150);
                }
            }
        }
    }
}
