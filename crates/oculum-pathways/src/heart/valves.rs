//! Pressure lost over a narrowed valve, from the flow of the resting heart (`oculum-physiology`).

use crate::state::{Fault, State};
use oculum_physiology::CardiacCycle;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gradient {
    pub valve: &'static str,
    pub area_cm2: f64,
    /// Mean over the time the valve is open, mmHg.
    pub mean_mmhg: f64,
    /// Chamber before the valve, which has to press harder.
    pub loaded: &'static str,
}

/// Open area of a healthy valve, cm², and the constant of Gorlin's formula (Gorlin 1951).
const VALVES: [(&str, f64, f64, &str); 4] = [
    ("tricuspid", 7.0, 37.7, "ra"),
    ("pulmonary-valve", 3.0, 44.3, "rv"),
    ("mitral", 5.0, 37.7, "la"),
    ("aortic-valve", 3.5, 44.3, "lv"),
];

/// The stroke volume is kept at its resting value: a heart that weakens passes less and shows a smaller gradient.
pub fn gradients(state: &State) -> Vec<Gradient> {
    let cycle = CardiacCycle::RESTING;
    let t = cycle.timing();
    VALVES
        .iter()
        .filter_map(|&(valve, area, k, loaded)| {
            let Some(Fault::Narrowed(p)) = state.fault(valve) else { return None };
            let open_s = if k > 40.0 { t.relaxation - t.ejection } else { t.end - t.filling };
            let area_cm2 = area * (1.0 - f64::from(p) / 100.0);
            Some(Gradient { valve, area_cm2, mean_mmhg: (cycle.stroke_ml / open_s / (k * area_cm2)).powi(2), loaded })
        })
        .collect()
}
