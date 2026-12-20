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

/// Stateless deterministic noise for shimmer/sparkle, continuous in t.
#[inline]
pub fn sparkle(a: f64, t: f64) -> f64 {
    let s = (a * 12.9898 + t * 1.7).sin() * 43758.5453;
    let n = s - s.floor();
    let wobble = 0.5 + 0.5 * (t * 9.1 + a * 5.3).sin();
    0.45 * n + 0.55 * wobble
}

/// Wrap an angle in degrees into [0, 360).
#[inline]
pub fn wrap_deg(deg: f64) -> f64 {
    ((deg % 360.0) + 360.0) % 360.0
}
