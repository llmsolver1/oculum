//! One physiological clock for every moving part of OCULUM.
//!
//! Everything is a pure function of time in seconds, so any renderer, on any thread, native or wasm,
//! gets the same body at the same moment, and any moment can be sought directly.
//!
//! ```
//! use oculum_physiology::{Breath, CardiacCycle, Chamber, Valve};
//!
//! let heart = CardiacCycle::RESTING.at(12.34);
//! let ml = heart.volume(Chamber::LeftVentricle);
//! let open = heart.opening(Valve::Aortic); // 0 closed, 1 fully open
//! let lungs = Breath::RESTING.at(12.34).inspired_ml;
//! # assert!(ml > 0.0 && open >= 0.0 && lungs >= 0.0);
//! ```
//!
//! The heart is built in one direction only: cumulative flow through each valve → chamber volumes →
//! shape of the wall. Nothing can disagree, because nothing is authored twice.

#![forbid(unsafe_code)]

mod blood;
mod breath;
mod heart;

pub use blood::{BloodCell, BloodRoute, Place};
pub use breath::{Breath, BreathState};
pub use heart::{
    CardiacCycle, CardiacState, Chamber, ChamberShape, HeartSide, Phase, Timing, Valve, WallShape,
};

/// Resting heart rate used everywhere: OpenStax, Anatomy & Physiology 2e, section 19.4 ("an average
/// resting HR would be approximately 75 bpm"), openstax.org/books/anatomy-and-physiology-2e.
pub const HEART_RATE_BPM: f64 = 75.0;
/// Resting breathing rate: the middle of the 12 to 18 breaths per minute of the same book, section
/// 22.3. Five heartbeats fit one breath, so heart and lungs repeat together every 4 seconds.
pub const BREATHS_PER_MINUTE: f64 = 15.0;
/// Time after which heart and breathing are both back where they started.
pub const LOOP_SECONDS: f64 = 60.0 / BREATHS_PER_MINUTE;

/// Position within the heartbeat, 0..1, from the closure of the inlet valves.
pub fn beat_phase(seconds: f64) -> f64 {
    (seconds * HEART_RATE_BPM / 60.0).rem_euclid(1.0)
}

/// Position within the breath, 0..1, from the start of breathing in.
pub fn breath_phase(seconds: f64) -> f64 {
    (seconds * BREATHS_PER_MINUTE / 60.0).rem_euclid(1.0)
}

/// Smooth step from 0 at x = 0 to 1 at x = 1.
pub(crate) fn smooth(x: f64) -> f64 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}
