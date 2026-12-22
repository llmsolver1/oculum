//! Hands the shared heart and breathing clock to the scene shaders (slots 39 to 54 of
//! `common.wgsl`). The shaders draw these numbers and have no cycle of their own.

use super::{Ladder, calm};
use oculum_physiology::{BloodRoute, Breath, CardiacCycle, CardiacState, HeartSide, Phase, Valve};

pub(super) const SLOTS: usize = 16;

/// The scene stands still: less motion is asked for, or the adapter is too slow to animate.
fn frozen() -> bool {
    #[cfg(target_arch = "wasm32")]
    return calm() || crate::body::gpu::software();
    #[cfg(not(target_arch = "wasm32"))]
    calm()
}

/// Phase named in a pack's level (`"still"`), for the picture that level shows without motion.
pub(super) fn still_phase(name: Option<&str>) -> Option<Phase> {
    Some(match name {
        None => Phase::SlowFilling,
        Some("ejection") => Phase::Ejection,
        Some("filling") => Phase::RapidFilling,
        Some(_) => return None,
    })
}

pub(super) fn slots(z: &Ladder) -> [f32; SLOTS] {
    let seconds = if frozen() { CardiacCycle::RESTING.still(z.current().still) } else { f64::from(z.time) };
    let heart = CardiacCycle::RESTING.at(seconds);
    pack(&heart, Breath::RESTING.at(seconds).fullness)
}

fn pack(heart: &CardiacState, breath: f64) -> [f32; SLOTS] {
    let [left, right] = [HeartSide::Left, HeartSide::Right].map(|side| heart.wall(side));
    [
        heart.beat,
        breath,
        heart.opening(Valve::Mitral),
        heart.opening(Valve::Aortic),
        // Both sides pass the same volume at the same moment, so one shift serves both lines.
        BloodRoute::HEART.shift(heart, HeartSide::Left),
        heart.contraction(),
        left.ventricle.radial,
        left.ventricle.long,
        left.wall_mm,
        right.ventricle.radial,
        right.ventricle.long,
        right.wall_mm,
        left.atrium.radial,
        left.atrium.long,
        right.atrium.radial,
        right.atrium.long,
    ]
    .map(|v| v as f32)
}
