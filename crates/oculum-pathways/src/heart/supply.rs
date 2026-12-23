//! Blood for the heart muscle: how much of its need each part still gets.

use super::parts::muscle_keys;
use crate::network::{Carries, Kind, Network};
use crate::state::{Fault, State};

/// Healthy coronary arteries can carry about four times the need at rest.
const RESERVE: f64 = 4.0;
/// Need during hard work, against rest.
const EFFORT: f64 = 3.0;

/// Largest flow through a narrowed coronary artery, in multiples of the need at rest. It begins to fall
/// at about 40 % loss of diameter; at 85 % nothing is left above rest (Gould 1974, Uren 1994).
pub fn capacity(narrowed_percent: f64) -> f64 {
    let p = narrowed_percent.clamp(0.0, 100.0);
    match p {
        p if p <= 40.0 => RESERVE,
        p if p <= 85.0 => RESERVE + (1.0 - RESERVE) * (p - 40.0) / 45.0,
        p => (100.0 - p) / 15.0,
    }
}

#[derive(Clone, Debug)]
pub struct Supply {
    /// For each part of the network: share of its need that arrives, 0-1. 1 for parts that are not fed here.
    pub left: Vec<f64>,
    /// Muscle by segment (1-17, 18-20): lost through a full stop of the blood.
    pub stopped: [f64; 21],
    /// Muscle by segment: gets blood, but less than it needs.
    pub short: [f64; 21],
}

pub fn supply(state: &State, network: &Network) -> Supply {
    let flow = network.walk(Carries::Blood, |i, arrives| {
        let limit = match state.fault(network.parts[i].key) {
            Some(Fault::Blocked) if network.parts[i].kind == Kind::Vessel => 0.0,
            Some(Fault::Narrowed(p)) if network.parts[i].kind == Kind::Vessel => capacity(f64::from(p)) / RESERVE,
            _ => 1.0,
        };
        arrives.min(limit)
    });
    let need = if state.effort { EFFORT } else { 1.0 };
    let works = |arrives: f64| (arrives * RESERVE / need).min(1.0);
    // Less than a tenth of the need counts as none.
    let closed = |arrives: f64| arrives * RESERVE < 0.1;
    let left = network
        .parts
        .iter()
        .enumerate()
        .map(|(i, p)| match p.kind {
            Kind::Vessel => works(flow[i]),
            Kind::Muscle | Kind::Conduction if network.links.iter().any(|l| l.to == p.key && l.carries == Carries::Blood) => {
                network.fed(p.key, &flow, works)
            }
            _ => 1.0,
        })
        .collect::<Vec<_>>();
    let (mut stopped, mut short) = ([0.0; 21], [0.0; 21]);
    for (i, key) in muscle_keys().enumerate() {
        stopped[i + 1] = 1.0 - network.fed(key, &flow, |a| if closed(a) { 0.0 } else { 1.0 });
        let lost = network.index(key).map_or(0.0, |k| 1.0 - left[k]);
        short[i + 1] = (lost - stopped[i + 1]).max(0.0);
    }
    Supply { left, stopped, short }
}
