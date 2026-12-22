//! Weights of tissue that hangs together: neighbours in one layer must move alike where they touch.
use super::rig::{Rig, Tie};
use crate::solid::Solid;
use oculum_scene::math::{V3, smooth};
use std::sync::Arc;

/// How far from the extensor mechanism its movement has died away, in mm.
const REACH: f32 = 24.;

/// Tissue that is grown onto the extensor mechanism from the outer side (lateral retinaculum and
/// capsule, iliotibial tract, tendon of vastus lateralis). At its edge it moves exactly like the extensor;
/// further out it only bends with the knee. So the lateral flap stays on the everted patella in one piece.
pub fn beside_extensor(rig: &Rig, extensor: &Solid, p: V3) -> Tie {
    let (joints, own) = rig.extensor(p);
    let (_, still) = rig.soft(p);
    let share = 1. - smooth((extensor.at(p) - 0.8) / REACH);
    (joints, std::array::from_fn(|i| still[i] + (own[i] - still[i]) * share))
}
/// The same as a function of its own.
pub fn lateral(rig: &Arc<Rig>, extensor: &Solid) -> impl Fn(V3) -> Tie + Sync + Clone + 'static {
    let (r, e) = (rig.clone(), extensor.clone());
    move |p| beside_extensor(&r, &e, p)
}
