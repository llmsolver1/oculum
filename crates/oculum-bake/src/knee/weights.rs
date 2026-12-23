//! Weights of tissue that hangs together: neighbours in one layer must move alike where they touch.
use super::rig::{Rig, Tie, joint, rigid};
use crate::solid::Solid;
use oculum_scene::math::{V3, smooth};
use std::sync::Arc;

/// How far from the extensor mechanism its movement has died away, in mm.
const REACH: f32 = 24.;
/// The same for the belly of vastus lateralis, which gives over most of its length.
const BELLY: f32 = 90.;

/// Tissue that is grown onto the extensor mechanism from the outer side (lateral retinaculum and
/// capsule, iliotibial tract, tendon of vastus lateralis). At its edge it moves exactly like the extensor;
/// further out it only bends with the knee. So the lateral flap stays on the everted patella in one piece.
pub fn beside_extensor(rig: &Rig, extensor: &Solid, p: V3, reach: f32) -> Tie {
    mix(rig.soft(p), rig.extensor(p), 1. - smooth((extensor.at(p) - 0.8) / reach))
}
/// `share` of `b` and the rest of `a`. Together they may use four joints.
fn mix(a: Tie, b: Tie, share: f32) -> Tie {
    let (mut joints, mut weights, mut n) = ([0u8; 4], [0f32; 4], 0);
    for ((j, w), part) in [(a, 1. - share), (b, share)] {
        for (j, w) in j.into_iter().zip(w).filter(|(_, w)| *w * part > 1e-4) {
            let i = (0..n).find(|&i| joints[i] == j).unwrap_or(n);
            if i == n {
                assert!(n < 4, "more than four joints");
                (joints[n], n) = (j, n + 1);
            }
            weights[i] += w * part;
        }
    }
    (joints, weights)
}
/// The same as a function of its own.
pub fn lateral(rig: &Arc<Rig>, extensor: &Solid) -> impl Fn(V3) -> Tie + Sync + Clone + 'static {
    let (r, e) = (rig.clone(), extensor.clone());
    move |p| beside_extensor(&r, &e, p, REACH)
}
/// Vastus lateralis: pulled along by the quadriceps tendon it ends in. Its belly only shifts. A share of the
/// turned-over patella would swing it across the opened joint, so only the last mm turn with the tendon.
pub fn pulled_along(rig: &Arc<Rig>, extensor: &Solid) -> impl Fn(V3) -> Tie + Sync + Clone + 'static {
    let (r, e) = (rig.clone(), extensor.clone());
    move |p| {
        let away = e.at(p) - 0.8;
        let belly = mix(rigid("femur"), rigid("quad"), 1. - smooth(away / BELLY));
        mix(belly, r.extensor(p), 1. - smooth(away / 9.))
    }
}
/// Muscles that lie against the capsule at the back move like it there, or they would fold through it.
pub fn calf(rig: &Rig, p: V3) -> Tie {
    mix(rig.soft(p), behind_joint(p), smooth((-14. - p.z) / 14.))
}
/// Capsule, vessels and nerve behind the joint. Up to the level of the joint they lie on the back of the shin
/// bone and stay there; the fold of the bent knee is above it, not in front of its rim.
pub fn behind_joint(p: V3) -> Tie {
    let w = smooth((8. - p.y) / 24.);
    ([joint("femur"), joint("tibia"), 0, 0], [1. - w, w, 0., 0.])
}
/// The iliotibial tract: beside the patella it is part of the lateral flap; on the thigh it stays with the thigh.
pub fn tract(rig: &Arc<Rig>, extensor: &Solid) -> impl Fn(V3) -> Tie + Sync + Clone + 'static {
    let (r, e) = (rig.clone(), extensor.clone());
    move |p| mix(beside_extensor(&r, &e, p, REACH), r.soft(p), smooth((p.y - 30.) / 25.))
}
