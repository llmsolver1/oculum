//! The eye: from a fault in an artery, a nerve or the brain to the field of view and the pupils.

pub mod field;
pub mod parts;
pub mod pupil;

use crate::network::{Carries, Kind, Network};
use crate::state::{Fault, State};
use crate::why::Reason;
use field::Cell;
use oculum_vision::{FieldModel, MonocularEye};
use pupil::Pupils;

/// Right, then left.
pub const EYES: [MonocularEye; 2] = [MonocularEye::OD, MonocularEye::OS];

pub struct Effect {
    /// For each part of the network: how much of it works, 0-1.
    pub left: Vec<f64>,
    /// Field of view of the right and the left eye.
    pub fields: [FieldModel; 2],
    /// The cells the fields are made of, with what is left of each.
    pub cells: Vec<(Cell, f64)>,
    pub pupils: Pupils,
    /// The inner retina is without blood while the choroid behind it still shines through at the fovea.
    pub red_spot: [bool; 2],
    pub why: Vec<Reason>,
}

/// How much of each part works by itself: its own fault and its blood, not what comes before it.
pub(crate) fn works(state: &State, network: &Network) -> Vec<f64> {
    let blood = network.walk(Carries::Blood, |i, arrives| {
        if network.parts[i].kind == Kind::Vessel && state.fault(network.parts[i].key) == Some(Fault::Blocked) { 0.0 } else { arrives }
    });
    network
        .parts
        .iter()
        .enumerate()
        .map(|(i, p)| {
            // Tissue lives if at least half of its need arrives. A bypass is enough for that.
            let fed = if blood[i] >= 0.5 { 1.0 } else { 0.0 };
            let own = match state.fault(p.key) {
                Some(Fault::Blocked) => 0.0,
                Some(Fault::Weakened(lost)) => 1.0 - f64::from(lost) / 100.0,
                _ => 1.0,
            };
            if p.kind == Kind::Vessel { fed } else { fed * own }
        })
        .collect()
}

pub fn effect(state: &State) -> Effect {
    let network = state.network();
    let left = works(state, &network);
    let cells: Vec<(Cell, f64)> = Cell::all().map(|c| (c, c.seen(&network, &left))).collect();
    let fields = [0, 1].map(|eye| field::model(EYES[eye], &cells));
    let pupils = pupil::pupils(&network, &left, &cells);
    let of = |stem: &str, eye: usize| {
        let key = format!("{stem}-{}", ["r", "l"][eye]);
        network.index(&key).map_or(1.0, |i| left[i])
    };
    let red_spot = [0, 1].map(|eye| {
        ["inner-ut", "inner-lt"].iter().all(|s| of(s, eye) == 0.0) && of("outer-t", eye) == 1.0 && !variant(state, eye)
    });
    let mut effect = Effect { left, fields, cells, pupils, red_spot, why: Vec::new() };
    effect.why = crate::why::eye(state, &network, &effect);
    effect
}

pub(crate) fn variant(state: &State, eye: usize) -> bool {
    [state.variants.cilioretinal.0, state.variants.cilioretinal.1][eye]
}
