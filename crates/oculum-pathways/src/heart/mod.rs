//! The heart: from a fault in an artery or in the conduction system to the electrocardiogram.

pub mod activation;
pub mod ecg;
pub mod muscle;
pub mod parts;
pub mod rhythm;
pub mod supply;
pub mod valves;

use crate::network::{Carries, Kind, Network};
use crate::state::{Fault, Stage, State};
use crate::why::Reason;
use ecg::{Cell, Ventricles, Wave, cells_by};
use muscle::{LEADS, Layer, Muscle};
use rhythm::{Beat, Origin, Rhythm};
use supply::Supply;

/// Numbers read from the calculated curves, as one reads them from paper.
#[derive(Clone, Debug, PartialEq)]
pub struct Numbers {
    /// Beats of the ventricles in a minute, mean over the strip.
    pub rate_bpm: f64,
    /// Start of P to start of QRS. `None`: no fixed relation, or no P wave.
    pub pr_ms: Option<f64>,
    pub qrs_ms: f64,
    pub qt_ms: f64,
    /// Mean direction of the QRS complex in the frontal plane: 0 to the left, 90 down.
    pub axis_deg: f64,
    /// ST against the line before QRS, 40 ms after the end of QRS, mV.
    pub st_mv: [f64; 12],
    /// Largest deflection of the T wave with its sign, mV.
    pub t_mv: [f64; 12],
}

/// First downward, upward and second downward deflection of a QRS complex, mV (all positive or 0).
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Shape {
    pub q: f64,
    pub q_ms: f64,
    pub r: f64,
    pub s: f64,
    /// A second upward deflection after S.
    pub r2: f64,
}

#[derive(Clone, Debug)]
pub struct Effect {
    /// For each part of the network: how much of it still works or arrives, 0-1.
    pub left: Vec<f64>,
    pub supply: Supply,
    /// When the current reaches each part of the conduction system, ms after the sinus node.
    /// `None`: it does not.
    pub current_ms: Vec<Option<f64>>,
    /// Mean time at which each segment (1-17, 18-20) is switched on, ms after the first muscle.
    pub segment_ms: [f64; 21],
    /// Share of the muscle of the left ventricle that does not get enough blood.
    pub muscle_short: f64,
    pub rhythm: Rhythm,
    /// One beat of the atria and one of the ventricles.
    pub p_wave: Wave,
    pub ventricles: Ventricles,
    pub numbers: Numbers,
    pub shapes: [Shape; 12],
    pub valves: Vec<valves::Gradient>,
    /// Conduction tissue whose artery is closed: it may fail, the model does not switch it off.
    pub at_risk: Vec<&'static str>,
    pub why: Vec<Reason>,
}

/// Muscle that has been without blood for some time, for a share `lost` of the wall that is hit.
///
/// Minutes: recovery shortens, T grows. Hours: raised rest and flattened active state, ST rises.
/// Days: the inner layer is dead, the outer recovers late, T turns over. Old: scar through the wall.
fn stopped_cell(stage: Stage, inner: bool, lost: f64) -> Cell {
    // The lining is bathed in the blood of the cavity, and the outer layer loses the height of its active
    // state first (Di Diego 2003). The share is an estimate.
    let k = if inner { 0.6 } else { 1.0 };
    match stage {
        Stage::Minutes => Cell { flat: 0.05 * lost * k, leaky: 0.03 * lost * k, longer: -45.0 * lost, dead: false },
        Stage::Hours => Cell { flat: 0.22 * lost * k, leaky: 0.16 * lost * k, longer: -25.0 * lost, dead: false },
        Stage::Days if inner && lost > 0.45 => Cell { dead: true, ..Cell::default() },
        Stage::Days => Cell { flat: 0.05 * lost, leaky: 0.0, longer: 70.0 * lost, dead: false },
        Stage::Old => Cell { dead: lost > 0.45, ..Cell::default() },
    }
}

fn cells(supply: &Supply, stage: Stage) -> Vec<Cell> {
    // Too little blood hurts the inner layer. The ST change this gives does not show the place:
    // it is the same for every artery (Li 1998, Dunn 1981). So the inner layer of the whole left
    // ventricle takes part, in proportion to the muscle that is short of blood.
    let everywhere = left_mean(&supply.short);
    let short = if everywhere > 0.02 { 0.35 + 0.65 * everywhere } else { 0.0 };
    cells_by(|segment, layer, right_septum| {
        let inner = matches!(layer, Layer::LeftInner | Layer::RightInner) || right_septum;
        let lost = supply.stopped[segment as usize];
        if lost > 0.0 {
            return stopped_cell(stage, matches!(layer, Layer::LeftInner | Layer::RightInner), lost);
        }
        if inner && !right_septum && segment <= 17 && short > 0.0 {
            return Cell { flat: 0.07 * short, leaky: 0.07 * short, ..Cell::default() };
        }
        Cell::default()
    })
}

/// Mean over the left ventricle, each segment with its share of the muscle.
fn left_mean(by_segment: &[f64; 21]) -> f64 {
    by_segment[1..=17].iter().sum::<f64>() / 17.0
}

pub fn effect(state: &State) -> Effect {
    let network = state.network();
    let supply = supply::supply(state, &network);
    let (current_ms, rhythm) = rhythm::rhythm(state, &network);
    let ventricles = ecg::ventricles(&rhythm.arrivals, &cells(&supply, state.stage), rhythm.ventricle_bpm);
    let p_wave = ecg::atria();

    let first = ventricles.active_ms.iter().copied().fold(f64::INFINITY, f64::min);
    let mut segment_ms = [0.0; 21];
    for (s, out) in segment_ms.iter_mut().enumerate().skip(1) {
        let times: Vec<f64> = Muscle::get().nodes.iter().zip(&ventricles.active_ms).filter(|n| n.0.segment as usize == s).map(|n| n.1 - first).collect();
        *out = times.iter().sum::<f64>() / times.len() as f64;
    }
    let (numbers, shapes) = read(&ventricles, &rhythm);
    let mut left = supply.left.clone();
    for (i, part) in network.parts.iter().enumerate() {
        if part.kind == Kind::Conduction {
            left[i] = if current_ms[i].is_some() { 1.0 } else { 0.0 };
        }
    }
    let at_risk = network
        .parts
        .iter()
        .enumerate()
        .filter(|(i, p)| p.kind == Kind::Conduction && supply.left[*i] < 0.5)
        .map(|(_, p)| p.key)
        .collect::<Vec<_>>();
    let muscle_short = (1..=17).map(|s| supply.stopped[s] + supply.short[s]).sum::<f64>() / 17.0;
    let valves = valves::gradients(state);
    let mut effect = Effect {
        left, supply, current_ms, segment_ms, muscle_short, rhythm, p_wave, ventricles, numbers, shapes, valves, at_risk, why: Vec::new(),
    };
    effect.why = crate::why::heart(state, &network, &effect);
    effect
}

/// Reads times, axis, ST and T from the curves of one beat.
fn read(v: &Ventricles, rhythm: &Rhythm) -> (Numbers, [Shape; 12]) {
    let first = v.active_ms.iter().copied().fold(f64::INFINITY, f64::min);
    let last = v.active_ms.iter().copied().fold(0.0, f64::max);
    let wave = &v.wave;
    let base: Vec<f64> = (0..12).map(|l| wave.at(l, first - 12.0)).collect();
    let value = |lead: usize, ms: f64| wave.at(lead, ms) - base[lead];
    let end = last + 4.0;
    let times = |from: f64, to: f64| (0..((to - from) / 2.0) as usize).map(move |i| from + i as f64 * 2.0);
    let area = |lead: usize| times(first - 4.0, end).map(|t| value(lead, t)).sum::<f64>();
    // aVF seen on the same scale as I: 2/√3.
    let axis_deg = (area(5) * 2.0 / 3f64.sqrt()).atan2(area(0)).to_degrees();
    let mut st_mv = [0.0; 12];
    let mut t_mv = [0.0; 12];
    let mut shapes = [Shape::default(); 12];
    let stop = wave.start_ms + wave.leads[0].len() as f64 * ecg::STEP_MS;
    for lead in 0..12 {
        st_mv[lead] = value(lead, end + 40.0);
        t_mv[lead] = times(end + 60.0, stop - 4.0).map(|t| value(lead, t)).fold(0.0, |a: f64, b| if b.abs() > a.abs() { b } else { a });
        shapes[lead] = shape(times(first - 4.0, end + 2.0).map(|t| value(lead, t)));
    }
    let size = |t: f64| (0..12).map(|l| value(l, t).powi(2)).sum::<f64>().sqrt();
    let largest = times(end + 60.0, stop - 4.0).map(size).fold(0.0, f64::max);
    let qt_end = times(end + 60.0, stop - 4.0).rfind(|&t| size(t) > 0.05 * largest).unwrap_or(end);
    let pr_ms = rhythm.pr_ms.map(|pr| pr + first);
    let numbers = Numbers { rate_bpm: rhythm.mean_bpm(), pr_ms, qrs_ms: end - (first - 4.0), qt_ms: qt_end - first, axis_deg, st_mv, t_mv };
    (numbers, shapes)
}

/// Splits a QRS complex into its deflections. Less than 0.03 mV is no deflection.
fn shape(samples: impl Iterator<Item = f64>) -> Shape {
    let mut out = Shape::default();
    let (mut seen_up, mut seen_down_after) = (false, false);
    for v in samples {
        if v < -0.03 {
            if seen_up {
                out.s = out.s.max(-v);
                seen_down_after = true;
            } else {
                out.q = out.q.max(-v);
                out.q_ms += ecg::STEP_MS;
            }
        } else if v > 0.03 {
            if seen_down_after {
                out.r2 = out.r2.max(v);
            } else {
                out.r = out.r.max(v);
                seen_up = true;
            }
        }
    }
    out
}

impl Effect {
    /// The twelve leads over `seconds`, one sample every `step_ms`, mV. Rests on the line between beats.
    pub fn strip(&self, seconds: f64, step_ms: f64) -> Vec<Vec<f64>> {
        let samples = (seconds * 1000.0 / step_ms) as usize;
        let base: Vec<f64> = (0..12).map(|l| self.ventricles.wave.at(l, self.ventricles.wave.start_ms + 4.0)).collect();
        (0..12)
            .map(|lead| {
                let mut row = vec![0.0; samples];
                let mut put = |wave: &Wave, at_ms: f64, base: f64| {
                    let from = at_ms + wave.start_ms;
                    let to = from + (wave.leads[lead].len() - 1) as f64 * ecg::STEP_MS;
                    let (a, b) = ((from / step_ms).ceil().max(0.0) as usize, ((to / step_ms).max(0.0) as usize).min(samples));
                    for (i, r) in row.iter_mut().enumerate().take(b).skip(a) {
                        *r += wave.at(lead, i as f64 * step_ms - at_ms) - base;
                    }
                };
                for beat in self.rhythm.beats(seconds * 1000.0) {
                    match beat {
                        Beat { origin: Origin::Atria, at_ms } => put(&self.p_wave, at_ms, 0.0),
                        Beat { origin: Origin::Ventricles, at_ms } => put(&self.ventricles.wave, at_ms, base[lead]),
                    }
                }
                row
            })
            .collect()
    }

    pub fn st(&self, lead: &str) -> f64 {
        LEADS.iter().position(|l| *l == lead).map_or(0.0, |i| self.numbers.st_mv[i])
    }

    pub fn shape(&self, lead: &str) -> Shape {
        LEADS.iter().position(|l| *l == lead).map(|i| self.shapes[i]).unwrap_or_default()
    }
}

/// Parts of the conduction system that a fault stands on, for the texts.
pub(crate) fn blocked(state: &State, key: &str) -> bool {
    state.fault(key) == Some(Fault::Blocked)
}

/// Time at which the current arrives in each part.
pub(crate) fn walk_current(state: &State, network: &Network) -> Vec<Option<f64>> {
    let mut at = vec![None; network.parts.len()];
    for (i, part) in network.parts.iter().enumerate() {
        if part.kind != Kind::Conduction {
            continue;
        }
        let mut ways = network.links.iter().filter(|l| l.to == part.key && l.carries == Carries::Current).peekable();
        let arrives = if ways.peek().is_none() {
            Some(0.0)
        } else {
            ways.filter_map(|l| at[network.index(l.from)?]).min_by(f64::total_cmp)
        };
        at[i] = match state.fault(part.key) {
            Some(Fault::Blocked) => None,
            Some(Fault::Delayed(ms)) => arrives.map(|a| a + rhythm::takes_ms(part.key) + f64::from(ms)),
            _ => arrives.map(|a| a + rhythm::takes_ms(part.key)),
        };
    }
    at
}
