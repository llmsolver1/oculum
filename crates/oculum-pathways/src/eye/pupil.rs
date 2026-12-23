//! Reaction of both pupils to light in one eye.

use super::field::Cell;
use crate::network::Network;

/// Share of the light signal of each eye that crosses to the other side. Measured in people with a
/// lesion of one tract: 54 to 67 % (Kardon 2006).
const CROSSES: f64 = 0.6;
/// Weight of the zones of the field for the pupil: the middle counts more. Our estimate.
const ZONE_WEIGHT: [f64; 4] = [0.3, 0.3, 0.33, 0.07];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pupils {
    /// `[light in the right / left eye][right / left pupil]`: strength of the reaction, 0-1.
    pub reaction: [[f64; 2]; 2],
    /// How much light signal each eye sends to the brain stem, 0-1.
    pub signal: [f64; 2],
    /// Eye whose light reaction is weaker than that of the other (0 right, 1 left), and by how much:
    /// both pupils widen when the light swings to it.
    pub weaker: Option<(usize, f64)>,
    /// This pupil stays wide whichever eye is lit.
    pub fixed: [bool; 2],
}

pub fn pupils(network: &Network, left: &[f64], cells: &[(Cell, f64)]) -> Pupils {
    let works = |stem: &str, side: usize| network.index(&format!("{stem}-{}", ["r", "l"][side])).map_or(1.0, |i| left[i]);
    // Signal of each eye at the pretectal nuclei of each side.
    let mut arrives = [[0.0; 2]; 2];
    for (cell, _) in cells {
        let zones: f64 = ZONE_WEIGHT[..if cell.temporal() { 4 } else { 3 }].iter().sum();
        let half = if cell.temporal() { CROSSES } else { 1.0 - CROSSES };
        let weight = half * ZONE_WEIGHT[cell.zone] / zones / 2.0;
        let brain = usize::from(cell.brain() == "l");
        arrives[cell.eye][brain] += weight * Cell::passes(network, left, &cell.front(network)) * works("pretectal", brain);
    }
    // Each side reaches the nuclei of both pupils: light in one eye narrows both alike.
    let out = [0, 1].map(|p| works("pupil-nucleus", p) * works("third", p) * works("iris", p));
    let signal = arrives.map(|a| a[0] + a[1]);
    let reaction = signal.map(|s| [s * out[0], s * out[1]]);
    let (weak, strong) = if signal[0] <= signal[1] { (0, 1) } else { (1, 0) };
    let gap = if signal[strong] > 0.0 { 1.0 - signal[weak] / signal[strong] } else { 0.0 };
    // It takes at least one moving pupil to see it, and a small gap is within the normal scatter.
    let weaker = (gap > 0.1 && out.iter().any(|&o| o > 0.1)).then_some((weak, gap));
    Pupils { reaction, signal, weaker, fixed: out.map(|o| o < 0.1) }
}
