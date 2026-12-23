//! Twelve leads from the state of every point of the muscle.

use super::activation::{Arrivals, activate};
use super::muscle::{LEAD_VECTORS, LEADS, Layer, Muscle, NODES, V3, dot, lead_weights};

/// Time between two samples, ms.
pub const STEP_MS: f64 = 2.0;
/// Time shown before the first muscle of the ventricles is active, ms.
const BEFORE_MS: f64 = 40.0;

/// Signal of the muscle in mV on the skin for one unit of [`lead_weights`]. One number for all leads,
/// set so that the largest R wave of the chest leads is about 1 to 1.5 mV.
const SCALE: f64 = 6.74e-6;

/// Duration of the active state at 75 beats a minute, ms. The outside recovers first although it is
/// switched on last; this makes the T wave point the way of the R wave (Yan 1998).
const LONG_INNER: f64 = 285.0;
const LONG_OUTER: f64 = 266.5;
/// Width of the flanks. The upstroke stands for the whole patch around a point, not for one cell.
const UPSTROKE: f64 = 2.6;
const RECOVERY: f64 = 17.0;

/// How one point of the muscle differs from healthy muscle.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Cell {
    /// Share of the height of the active state that is missing, 0-1.
    pub flat: f64,
    /// Rest is raised by this share of the healthy height.
    pub leaky: f64,
    /// Change of the duration of the active state, ms.
    pub longer: f64,
    /// Scar: carries no current of its own and takes the state of its surroundings.
    pub dead: bool,
}

/// One beat of the ventricles or atria: signal over time for the twelve leads.
#[derive(Clone, Debug, PartialEq)]
pub struct Wave {
    /// Time of the first sample, ms, against the moment the current leaves the bundle of His
    /// (ventricles) or the sinus node (atria).
    pub start_ms: f64,
    /// `[lead][sample]` in mV.
    pub leads: Vec<Vec<f64>>,
}

impl Wave {
    pub fn at(&self, lead: usize, ms: f64) -> f64 {
        let x = (ms - self.start_ms) / STEP_MS;
        if x < 0.0 {
            return 0.0;
        }
        let i = x as usize;
        let row = &self.leads[lead];
        match (row.get(i), row.get(i + 1)) {
            (Some(a), Some(b)) => a + (b - a) * (x - i as f64),
            _ => 0.0,
        }
    }
}

/// Beyond this many widths a flank is over.
const EDGE: f64 = 7.0;

fn step(x: f64) -> f64 {
    1.0 / (1.0 + (-x).exp())
}

/// Leads that are calculated; the other four follow from I and II.
const MEASURED: [usize; 8] = [0, 1, 6, 7, 8, 9, 10, 11];

/// III, aVR, aVL and aVF follow from I and II.
fn complete(mut rows: Vec<Vec<f64>>) -> Vec<Vec<f64>> {
    for i in 0..rows[0].len() {
        let (one, two) = (rows[0][i], rows[1][i]);
        rows[2][i] = two - one;
        rows[3][i] = -(one + two) / 2.0;
        rows[4][i] = one - two / 2.0;
        rows[5][i] = two - one / 2.0;
    }
    rows
}

#[derive(Clone, Debug, PartialEq)]
pub struct Ventricles {
    /// When each point is switched on, ms after the current leaves the bundle of His.
    pub active_ms: Vec<f64>,
    pub wave: Wave,
}

pub fn ventricles(arrivals: &Arrivals, cells: &[Cell], rate_bpm: f64) -> Ventricles {
    let muscle = Muscle::get();
    let active_ms = activate(arrivals);
    let first = active_ms.iter().copied().fold(f64::INFINITY, f64::min);
    // Shorter beats, shorter recovery (cube root, Fridericia).
    let stretch = (75.0 / rate_bpm).cbrt();
    let start = first - BEFORE_MS;
    let samples = ((BEFORE_MS + 200.0 + LONG_INNER * stretch + 6.0 * RECOVERY + 60.0) / STEP_MS) as usize;
    let weights = weights_without_scar(cells);
    let mut rows = vec![vec![0.0; samples]; LEADS.len()];
    let mut change = vec![0.0; samples];
    for (i, node) in muscle.nodes.iter().enumerate() {
        let cell = cells[i];
        if cell.dead {
            continue;
        }
        // Both sides of the septum are linings.
        let long = if node.is_inner() || node.is_right_septum() { LONG_INNER } else { LONG_OUTER };
        let long = if node.is_right() { long - 10.0 } else { long };
        let on = active_ms[i];
        let off = on + (long + cell.longer) * stretch;
        // Only the change against rest reaches an electrocardiogram: recorders remove the constant part.
        let height = 1.0 - cell.flat - cell.leaky;
        // The signal is flat except while the point switches on and off. Only its changes are added up;
        // the running sum at the end turns them into the curves.
        let mut flank = |rows: &mut [Vec<f64>], at: f64, width: f64, height: f64| {
            let from = (((at - EDGE * width - start) / STEP_MS).max(0.0) as usize).min(samples);
            let to = (((at + EDGE * width - start) / STEP_MS) as usize + 2).min(samples);
            let mut before = 0.0;
            for (k, c) in change[from..to].iter_mut().enumerate() {
                let now = if from + k + 1 == to { 1.0 } else { step((start + (from + k) as f64 * STEP_MS - at) / width) };
                *c = (now - before) * height;
                before = now;
            }
            for lead in MEASURED {
                let w = weights[lead][i] * SCALE * 100.0;
                for (r, c) in rows[lead][from..to].iter_mut().zip(&change[from..to]) {
                    *r += w * c;
                }
            }
        };
        flank(&mut rows, on, UPSTROKE, height);
        flank(&mut rows, off, RECOVERY, -height);
    }
    for lead in MEASURED {
        let mut sum = 0.0;
        for r in &mut rows[lead] {
            sum += *r;
            *r = sum;
        }
    }
    Ventricles { active_ms, wave: Wave { start_ms: start, leads: complete(rows) } }
}

/// A scar has no current of its own: its surface takes the mean of its living neighbours, step by step
/// from the edge inwards. The same as handing its weight on to them.
fn weights_without_scar(cells: &[Cell]) -> Vec<Vec<f64>> {
    let mut weights = lead_weights().clone();
    let dead: Vec<usize> = (0..NODES).filter(|&i| cells[i].dead).collect();
    let edges = &Muscle::get().edges;
    for lead in MEASURED {
        let row = &mut weights[lead];
        for _ in 0..60 {
            for &i in &dead {
                let share = row[i] / edges[i].len() as f64;
                row[i] = 0.0;
                for &(to, _) in &edges[i] {
                    row[to as usize] += share;
                }
            }
        }
    }
    weights
}

/// Right then left atrium, each as one wave that moves in one direction: start, end (ms) and direction.
const ATRIA: [(f64, f64, V3, f64); 2] = [(0.0, 75.0, [0.45, 0.85, 0.45], 0.105), (30.0, 108.0, [0.85, 0.35, -0.55], 0.085)];

pub fn atria() -> Wave {
    let samples = (130.0 / STEP_MS) as usize;
    let rows = LEAD_VECTORS
        .iter()
        .map(|&v| {
            (0..samples)
                .map(|k| {
                    let t = k as f64 * STEP_MS;
                    ATRIA.iter().map(|&(from, to, way, mv)| {
                        let u = ((t - from) / (to - from)).clamp(0.0, 1.0);
                        mv * dot(v, way) * (std::f64::consts::PI * u).sin().powi(2)
                    }).sum()
                })
                .collect()
        })
        .collect();
    Wave { start_ms: 0.0, leads: complete(rows) }
}

/// Layer and segment of the nodes, for whoever sets the cells.
pub fn cells_by(f: impl Fn(u8, Layer, bool) -> Cell) -> Vec<Cell> {
    Muscle::get().nodes.iter().map(|n| f(n.segment, n.layer, n.is_right_septum())).collect()
}
