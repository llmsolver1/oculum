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
const LIVE_MOTION_PIXELS: f32 = 1_200_000.;
/// Shaded megapixels for one-off (static) settled frames, and the ceiling of the governor.
pub(crate) const MAX_BUDGET_MP: f32 = 6.0;
pub(crate) const MAX_BUDGET_MP_HANDHELD: f32 = 2.4;
/// Starting point of the governor before any frame time is known.
pub(crate) const INITIAL_BUDGET_MP: f32 = 4.5;
const MIN_BUDGET_MP: f32 = 0.9;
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
    /// A muscle movement playing live (no film).
    LiveMotion,
    /// At rest. `animated` when breathing keeps redrawing it continuously.
    Settled { animated: bool },
}

/// The device the frame is for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Screen {
    /// Device pixels per logical point.
    pub scale: f32,
    pub handheld: bool,
    /// Governor budget for animated frames, in shaded megapixels.
    pub budget_mp: f32,
}

/// Size of one body frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Plan {
    /// Delivered frame in pixels.
    pub width: u32,
    pub height: u32,
    /// Shading supersample per axis (1 = shade at the delivered size).
    pub supersample: f32,
    /// The frame belongs to a continuous animation and its cost steers the governor.
    pub adaptive: bool,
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
    if ss.is_finite() { ss.clamp(1.0, 3.0) } else { 1.0 }
}

/// Governor ceiling for this device, in shaded megapixels.
pub(crate) fn budget_ceiling(handheld: bool) -> f32 {
    if handheld { MAX_BUDGET_MP_HANDHELD } else { MAX_BUDGET_MP }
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
        if !ms.is_finite() || ms < 4. { return; }
        if ms > 45. {
            self.fast = 0;
            // Reserve the smallest preview for sustained stalls. One
            // expensive pipeline compile alone must not select it.
            if self.tier>=4 {
                if ms>145. {self.tier=5;}
            } else {
                self.tier = (self.tier + if ms>100. {2} else {1}).min(4);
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

    pub fn cap_mesh(self, plan: &mut Plan, moving: bool, animated: bool) {
        if !moving && !animated { return; }
        let pixels = (plan.width * plan.height) as f32;
        let cap = self.moving_pixels() * if moving { 1. } else { 6. };
        if pixels > cap {
            let factor = (cap / pixels).sqrt();
            plan.width = (plan.width as f32 * factor).round().max(1.) as u32;
            plan.height = (plan.height as f32 * factor).round().max(1.) as u32;
        }
        if animated && self.tier >= 3 { plan.supersample = plan.supersample.min(1.25); }
    }

    pub fn scene(self, moving: bool, animated: bool, density: f32) -> (f32, f32) {
        let dpr2 = density.max(1.).powi(2);
        if moving {
            let budget = [260_000., 172_000., 103_000., 54_000., 26_000.,14_400.][self.tier as usize];
            return (if self.tier>=3 {-2.} else {-1.},budget/dpr2);
        }
        if animated {
            match self.tier {
                5 => return (-1., 96_000./dpr2),
                4 => return (0., 310_000./dpr2),
                3 => return (0., 680_000./dpr2),
                2 => return (0.5, 1_280_000./dpr2),
                1 => return (1., 2_500_000./dpr2),
                _ => {}
            }
        }
        exploration(false,density)
    }
}

#[cfg(target_arch="wasm32")]
mod measured {
    use super::*;
    use std::cell::Cell;
    thread_local! {
        static DISPLAY: Cell<Pace> = Cell::default();
        static MESH: Cell<Pace> = Cell::default();
        static LAST: Cell<f64> = const {Cell::new(0.)};
        static ACTIVE: Cell<bool> = const {Cell::new(false)};
    }

    pub(in crate::body) fn cost(mesh: bool, active: bool) -> Pace {
        ACTIVE.set(active);
        let mut pace = DISPLAY.get();
        if mesh { pace.tier = pace.tier.max(MESH.get().tier); }
        else if MESH.get().tier==5 { pace.tier=pace.tier.max(3); }
        pace
    }

    pub(in crate::body) fn interval_ms() -> u64 {
        [16,20,24,34,52,96][DISPLAY.get().tier as usize]
    }

    pub(crate) fn presented(now: f64) {
        let before = LAST.replace(if ACTIVE.replace(false) {now} else {0.});
        let ms = now-before;
        if before>0. && ms<5000. {
            let mut pace = DISPLAY.get();
            pace.observe(ms);
            DISPLAY.set(pace);
        }
    }

    pub(in crate::body) fn mesh_frame(ms:f64) {
        let mut pace = MESH.get();
        pace.observe(ms);
        MESH.set(pace);
        crate::perf::mark("mesh-pressure",pace.tier as f64);
    }
}

#[cfg(target_arch="wasm32")]
pub(super) use measured::{cost,interval_ms,mesh_frame};
#[cfg(target_arch="wasm32")]
pub(crate) use measured::presented;
#[cfg(not(target_arch="wasm32"))]
pub(super) fn cost(_:bool,_:bool) -> Pace { Pace::default() }
#[cfg(not(target_arch="wasm32"))]
pub(super) fn interval_ms()->u64 { 16 }

/// Plans the frame for a `w` x `h` point stage.
pub(crate) fn plan(w: f32, h: f32, screen: Screen, activity: Activity) -> Plan {
    let finite = |v: f32, fallback: f32| if v.is_finite() && v > 0. { v } else { fallback };
    let (w, h) = (finite(w, 1.), finite(h, 1.));
    let density = finite(screen.scale, 1.).clamp(1.0, MAX_DENSITY);
    let device = w * h * density * density;
    // Points to delivered pixels, never above the density and within a pixel cap.
    let fit = |pixels: f32| (pixels / device).sqrt().min(1.0) * density;
    let (factor, supersample, adaptive) = match activity {
        Activity::Moving => (fit(MOVING_PIXELS).min(0.5 * density), 1.0, false),
        Activity::Movie => {
            let f = fit(MOVIE_PIXELS);
            (f, (3_400_000. / (w * h * f * f)).sqrt().clamp(1.0, 1.5), false)
        }
        Activity::LiveMotion => (fit(LIVE_MOTION_PIXELS).min(0.72 * density), 1.0, false),
        Activity::Settled { animated } => {
            let f = fit(if screen.handheld {
                SETTLED_PIXELS_HANDHELD
            } else {
                SETTLED_PIXELS
            });
            let ceiling = budget_ceiling(screen.handheld);
            let budget = if animated {
                finite(screen.budget_mp, INITIAL_BUDGET_MP).min(ceiling)
            } else {
                ceiling
            };
            let pixels = w * h * f * f;
            // Settled frames are always supersampled; a slow GPU lowers the breathing frame
            // rate rather than the sharpness. The floor eases from 1.5x on coarse screens to
            // 1.25x on dense ones and never pushes the shaded size past the device ceiling.
            let dense = ((f - 1.25) / 0.5).clamp(0.0, 1.0);
            let floor = if screen.handheld { 1.25 } else { 1.5 - 0.25 * dense };
            let floor = floor.min((ceiling * 1e6 / pixels).sqrt()).max(1.0);
            let ss = (budget * 1e6 / pixels).sqrt().clamp(floor, MAX_SUPERSAMPLE);
            (f, (ss * SUPERSAMPLE_STEPS).floor() / SUPERSAMPLE_STEPS, animated)
        }
    };
    let side = |v: f32| (v * factor).round().clamp(1.0, 4096.0) as u32;
    Plan {
        width: side(w),
        height: side(h),
        supersample,
        adaptive,
    }
}

/// Frame-time governor: keeps a breathing body near 25–30 fps by shading fewer
/// supersamples when frames run long and recovering gradually with headroom, bounded by
/// the device `ceiling` so a fast phone never winds up past what it may use.
pub(crate) fn steer(budget_mp: f32, frame_ms: f64, ceiling: f32) -> f32 {
    let budget = if budget_mp.is_finite() {
        budget_mp
    } else {
        INITIAL_BUDGET_MP
    };
    let next = if frame_ms > 55. {
        budget * 0.85
    } else if frame_ms < 34. {
        budget * 1.05
    } else {
        budget
    };
    next.clamp(MIN_BUDGET_MP, ceiling.max(MIN_BUDGET_MP))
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
        budget_mp: INITIAL_BUDGET_MP,
    };

    fn settled(animated: bool) -> Activity {
        Activity::Settled { animated }
    }

    #[test]
    fn overload_drops_work_quickly_and_pause_always_refines() {
        let mut pace=Pace::default();
        let high=pace.scene(true,true,2.).1;
        for ms in [140.,115.] {pace.observe(ms);}
        assert_eq!(pace.tier,4);
        assert!(pace.scene(true,true,2.).1 < high/5.);
        assert_eq!(pace.scene(false,false,2.),exploration(false,2.));
        let mut frame=plan(1280.,800.,DESKTOP,Activity::Moving);
        pace.cap_mesh(&mut frame,true,false);
        assert!(frame.width*frame.height <= 69_000);
        for _ in 0..11 {pace.observe(16.7);}
        assert_eq!(pace.tier,4);
        for _ in 0..37 {pace.observe(16.7);}
        assert_eq!(pace.tier,0);
        assert_eq!(pace.scene(true,true,2.).1,high);
        for _ in 0..3 {pace.observe(380.);}
        assert_eq!(pace.tier,5);
        assert_eq!(pace.scene(false,false,1.),exploration(false,1.));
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
        let p = plan(1018., 785., DESKTOP, settled(false));
        assert_eq!((p.width, p.height), (1018, 785), "one texel per device pixel");
        assert_eq!(p.supersample, 2.0);
        assert!(!p.adaptive);
        assert_eq!(p.shaded(MAX_SIDE), (2036, 1570));
    }

    #[test]
    fn hidpi_follows_device_pixels_up_to_the_cap() {
        let retina = Screen { scale: 2., ..DESKTOP };
        let p = plan(800., 600., retina, settled(false));
        assert_eq!((p.width, p.height), (1600, 1200));
        assert!(p.supersample >= 1.25);
        // A large HiDPI screen is capped in delivered pixels, keeping the aspect.
        let p = plan(1920., 1080., retina, settled(true));
        assert!(p.width as f32 * p.height as f32 <= SETTLED_PIXELS * 1.01);
        let aspect = p.width as f32 / p.height as f32;
        assert!((aspect - 1920. / 1080.).abs() < 0.01);
        // Above 2x the frame stays at 2x.
        let p = plan(390., 844., Screen { scale: 3., handheld: true, ..DESKTOP }, settled(false));
        assert!(p.width <= 780);
    }

    #[test]
    fn moving_frames_are_coarse_and_single_sampled() {
        let p = plan(1018., 785., DESKTOP, Activity::Moving);
        assert_eq!(p.supersample, 1.0);
        assert!(p.width <= 509 && p.height <= 393, "{p:?}");
        assert!(p.width as f32 * p.height as f32 <= MOVING_PIXELS * 1.01);
        assert!(!p.adaptive);
    }

    #[test]
    fn breathing_uses_the_governor_but_never_drops_supersampling() {
        let slow = Screen { budget_mp: MIN_BUDGET_MP, ..DESKTOP };
        let p = plan(1018., 785., slow, settled(true));
        assert!(p.adaptive);
        assert_eq!(p.supersample, 1.5, "floor keeps settled frames antialiased");
        let fast = Screen { budget_mp: 100., ..DESKTOP };
        assert_eq!(plan(1018., 785., fast, settled(true)).supersample, 2.0);
    }

    #[test]
    fn floor_is_continuous_in_density_and_respects_the_ceiling() {
        let shaded_mp = |scale: f32| {
            let p = plan(1280., 800., Screen { scale, budget_mp: 0.0, ..DESKTOP }, settled(true));
            let (w, h) = p.shaded(MAX_SIDE);
            (w * h) as f32 / 1e6
        };
        let mut previous = shaded_mp(1.0);
        for k in 1..=40 {
            let now = shaded_mp(1.0 + k as f32 * 0.025);
            assert!(now <= MAX_BUDGET_MP * 1.02, "ceiling at step {k}: {now}");
            // Quantisation allows one supersample step (1/8) of change, never a jump.
            assert!((now - previous).abs() < 0.45 * now.max(previous), "jump at step {k}: {previous} -> {now}");
            previous = now;
        }
    }

    #[test]
    fn supersample_is_quantised_so_budget_drift_keeps_the_key() {
        let a = plan(1018., 785., Screen { budget_mp: 2.70, ..DESKTOP }, settled(true));
        let b = plan(1018., 785., Screen { budget_mp: 2.72, ..DESKTOP }, settled(true));
        assert_eq!(a.supersample, b.supersample);
        assert_eq!((a.supersample * 8.).fract(), 0.0);
    }

    #[test]
    fn mode_is_shared_by_render_and_clock() {
        let base = ModeInput { now_ms: 1000, ..Default::default() };
        assert_eq!(mode(base), Mode { moving: false, clock: true });
        assert!(mode(ModeInput { moving_until_ms: 1100, ..base }).moving);
        assert!(!mode(ModeInput { moving_until_ms: 900, ..base }).moving);
        assert!(!mode(ModeInput { subworkspace: true, ..base }).clock);
        assert!(!mode(ModeInput { review: true, ..base }).clock);
        assert!(!mode(ModeInput { sectioned: true, ..base }).clock);
    }

    #[test]
    fn unpadded_size_math_matches_shaded() {
        assert_eq!(shaded(100, 50, 2.0, MAX_SIDE), (200, 100));
        assert_eq!(shaded(100, 50, f32::NAN, MAX_SIDE), (100, 50));
        assert_eq!(shaded(5000, 10, 3.0, MAX_SIDE), (MAX_SIDE, 30));
    }

    #[test]
    fn degenerate_sizes_and_scales_stay_valid() {
        for (w, h, scale) in [(0., 0., 1.), (f32::NAN, 10., f32::NAN), (1e6, 1e6, 1.), (5., 5., 0.)] {
            let p = plan(w, h, Screen { scale, ..DESKTOP }, settled(false));
            assert!(p.width >= 1 && p.height >= 1 && p.width <= 4096 && p.height <= 4096);
            let (sw, sh) = p.shaded(MAX_SIDE);
            assert!(sw <= MAX_SIDE && sh <= MAX_SIDE);
            assert!(p.supersample.is_finite());
        }
    }

    #[test]
    fn governor_converges_and_stays_bounded() {
        let mut b = INITIAL_BUDGET_MP;
        for _ in 0..100 {
            b = steer(b, 80., MAX_BUDGET_MP);
        }
        assert_eq!(b, MIN_BUDGET_MP);
        for _ in 0..200 {
            b = steer(b, 10., MAX_BUDGET_MP);
        }
        assert_eq!(b, MAX_BUDGET_MP);
        assert_eq!(steer(3.0, 45., MAX_BUDGET_MP), 3.0, "dead band holds steady");
        assert_eq!(steer(f32::NAN, 45., MAX_BUDGET_MP), INITIAL_BUDGET_MP);
        // A phone never winds up past its own ceiling.
        let mut b = MAX_BUDGET_MP_HANDHELD;
        for _ in 0..50 {
            b = steer(b, 5., MAX_BUDGET_MP_HANDHELD);
        }
        assert_eq!(b, MAX_BUDGET_MP_HANDHELD);
    }
}
