//! Small deterministic math helpers shared by the field and scenario engines.

pub const DEG2RAD: f64 = std::f64::consts::PI / 180.0;
pub const RAD2DEG: f64 = 180.0 / std::f64::consts::PI;

#[inline]
pub fn clamp01(x: f64) -> f64 {
    x.clamp(0.0, 1.0)
}

#[inline]
pub fn clamp(x: f64, lo: f64, hi: f64) -> f64 {
    if x < lo {
        lo
    } else if x > hi {
        hi
    } else {
        x
    }
}

#[inline]
pub fn smoothstep(t: f64) -> f64 {
    let x = clamp01(t);
    x * x * (3.0 - 2.0 * x)
}

#[inline]
pub fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

/// Deterministic linear-congruential PRNG (no OS randomness anywhere in the domain).
#[derive(Clone, Copy, Debug)]
pub struct Rng {
    s: u32,
}

impl Rng {
    pub fn new(seed: u32) -> Self {
        Self {
            s: if seed == 0 { 1 } else { seed },
        }
    }

    #[inline]
    pub fn next_f64(&mut self) -> f64 {
        self.s = self.s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        f64::from(self.s) / 4_294_967_296.0
    }
}

/// Create a deterministic LCG closure-equivalent generator.
pub fn make_rng(seed: u32) -> Rng {
    Rng::new(seed)
}

/// Stateless deterministic hash → [0,1).
#[inline]
pub fn hash1(n: f64) -> f64 {
    let x = (n * 127.1 + 311.7).sin() * 43758.5453123;
    x - x.floor()
}

/// Lattice points per second of [`shimmer`]. A location brightens at most every second one, so it
/// flashes at most once in two seconds. WCAG 2.2 success criterion 2.3.1 allows three per second.
pub const SHIMMER_HZ: f64 = 1.0;
const SHIMMER_CELLS: f64 = 18.0;

/// Smooth noise, 0..1, around a rim at angle `theta` (rad): interpolated between random values one
/// second apart, so it holds no frequency that a slow frame rate could alias. It changes by at most
/// 1.5 × [`SHIMMER_HZ`] per second. `seconds` = 0 gives a still pattern.
pub fn shimmer(theta: f64, seconds: f64) -> f64 {
    let a = (theta / std::f64::consts::TAU).rem_euclid(1.0) * SHIMMER_CELLS;
    let t = seconds * SHIMMER_HZ;
    let (a0, t0) = (a.floor(), t.floor());
    let at = |da: f64, dt: f64| hash1((a0 + da) % SHIMMER_CELLS + 57.0 * (t0 + dt).rem_euclid(4096.0));
    let (fa, ft) = (smoothstep(a - a0), smoothstep(t - t0));
    lerp(lerp(at(0.0, 0.0), at(1.0, 0.0), fa), lerp(at(0.0, 1.0), at(1.0, 1.0), fa), ft)
}

/// Wrap an angle in degrees into [0, 360).
#[inline]
pub fn wrap_deg(deg: f64) -> f64 {
    ((deg % 360.0) + 360.0) % 360.0
}
