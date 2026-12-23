//! Which parts of the conduction system pass the current on, and which beats follow.

use super::activation::Arrivals;
use crate::network::Network;
use crate::state::{Fault, State};

/// Time the current needs to pass a part, ms. Together about 160 ms from the sinus node to the first
/// muscle of the ventricles, in the middle of the normal range (Mason 2007: 113 to 212 ms).
/// The split between the parts is a usual teaching value, not from one study.
pub fn takes_ms(part: &str) -> f64 {
    match part {
        "atria-paths" => 35.0,
        "av-node" => 85.0,
        "his" => 15.0,
        "rbb" | "lbb" => 15.0,
        "laf" | "lpf" | "lmf" => 10.0,
        "purkinje-r" => 10.0,
        _ => 0.0,
    }
}

const SINUS_BPM: f64 = 75.0;
const EFFORT_BPM: f64 = 120.0;
/// Reserve rhythms: near the AV node, and far below it (Kusumoto 2019: lower is slower and less sure).
const NODE_BPM: f64 = 45.0;
const FAR_BPM: f64 = 32.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    Atria,
    Ventricles,
}

/// `at_ms`: when the wave of [`super::ecg::Wave`] has its time zero.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Beat {
    pub origin: Origin,
    pub at_ms: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Every beat of the sinus node reaches the ventricles.
    Conducted,
    /// The way through the AV node gets longer beat by beat until one is lost.
    LongerThenLost,
    /// Single beats are lost without warning.
    SuddenlyLost,
    /// Nothing passes; the ventricles follow a reserve rhythm from near the AV node.
    ReserveNear,
    /// Nothing passes; the reserve rhythm starts far down in the ventricles.
    ReserveFar,
    /// The sinus node is silent; the region of the AV node leads.
    NoSinus,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Rhythm {
    pub kind: Kind,
    pub atria_bpm: Option<f64>,
    pub ventricle_bpm: f64,
    pub arrivals: Arrivals,
    /// From the sinus node to the bundle of His being left, ms, if it is fixed.
    pub pr_ms: Option<f64>,
    /// The same with a fault that drops beats: one entry for each beat of the group, `None` is lost.
    group: Vec<Option<f64>>,
}

pub(crate) fn rhythm(state: &State, network: &Network) -> (Vec<Option<f64>>, Rhythm) {
    let mut at = super::walk_current(state, network);
    let time = |at: &[Option<f64>], key: &str| network.index(key).and_then(|i| at[i]);
    let rate = if state.effort { EFFORT_BPM } else { SINUS_BPM };
    let node_lost = [Some(Fault::Dropping)].contains(&state.fault("av-node"));
    let his_lost = state.fault("his") == Some(Fault::Dropping);

    let his = time(&at, "his");
    let bundles = |at: &[Option<f64>], his: f64| {
        let end = |key: &str| time(at, key).map(|t| t - his);
        Arrivals { right: end("purkinje-r"), left_front: end("laf"), left_middle: end("lmf"), left_back: end("lpf"), focus: None }
    };
    let reached = |a: &Arrivals| a.right.is_some() || a.left_front.is_some() || a.left_back.is_some();
    let sinus = state.fault("sinus-node") != Some(Fault::Blocked);
    let atria = sinus && state.fault("atria-paths") != Some(Fault::Blocked);

    // With a silent way above, the region below the block leads. Time runs from there.
    let below = |state: &State| {
        let mut open = state.clone();
        open.faults.retain(|f| !matches!(f.0, "sinus-node" | "atria-paths" | "av-node"));
        super::walk_current(&open, network)
    };
    let slow = |kind, bpm, arrivals, atria: bool| Rhythm {
        kind,
        atria_bpm: atria.then_some(rate),
        ventricle_bpm: bpm,
        arrivals,
        pr_ms: None,
        group: Vec::new(),
    };
    if let Some(his) = his {
        let arrivals = bundles(&at, his);
        if reached(&arrivals) {
            let (kind, group) = if node_lost {
                (Kind::LongerThenLost, vec![Some(his), Some(his + 90.0), Some(his + 130.0), None])
            } else if his_lost {
                (Kind::SuddenlyLost, vec![Some(his), Some(his), None])
            } else {
                (Kind::Conducted, vec![Some(his)])
            };
            let pr_ms = (kind != Kind::LongerThenLost).then_some(his);
            return (at, Rhythm { kind, atria_bpm: Some(rate), ventricle_bpm: rate, arrivals, pr_ms, group });
        }
    } else {
        let lower = below(state);
        if let Some(his) = time(&lower, "his") {
            let arrivals = bundles(&lower, his);
            if reached(&arrivals) {
                // Reserve from the region of the AV node: the ventricles are reached the usual way.
                for key in ["his", "rbb", "lbb", "laf", "lpf", "lmf", "purkinje-r", "purkinje-l"] {
                    if let Some(i) = network.index(key) {
                        at[i] = lower[i].map(|t| t - his);
                    }
                }
                let kind = if atria { Kind::ReserveNear } else { Kind::NoSinus };
                return (at, slow(kind, NODE_BPM, arrivals, atria));
            }
        }
    }
    let none = Arrivals { right: None, left_front: None, left_middle: None, left_back: None, focus: Some(0.0) };
    (at, slow(Kind::ReserveFar, FAR_BPM, none, atria))
}

impl Rhythm {
    pub fn mean_bpm(&self) -> f64 {
        if self.group.is_empty() {
            return self.ventricle_bpm;
        }
        self.ventricle_bpm * self.group.iter().flatten().count() as f64 / self.group.len() as f64
    }

    /// PR interval of each beat of a group with lost beats, counted to the bundle of His.
    pub fn group(&self) -> &[Option<f64>] {
        &self.group
    }

    pub fn beats(&self, until_ms: f64) -> Vec<Beat> {
        let mut beats = Vec::new();
        if let Some(bpm) = self.atria_bpm {
            let every = 60_000.0 / bpm;
            for n in 0..(until_ms / every) as usize + 1 {
                let at_ms = 120.0 + n as f64 * every;
                beats.push(Beat { origin: Origin::Atria, at_ms });
                if let Some(Some(after)) = (!self.group.is_empty()).then(|| self.group[n % self.group.len()]) {
                    beats.push(Beat { origin: Origin::Ventricles, at_ms: at_ms + after });
                }
            }
        }
        if self.group.is_empty() {
            let every = 60_000.0 / self.ventricle_bpm;
            beats.extend((0..(until_ms / every) as usize + 1).map(|n| Beat { origin: Origin::Ventricles, at_ms: 350.0 + n as f64 * every }));
        }
        beats
    }
}
