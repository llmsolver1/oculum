//! When each point of the ventricles is switched on: the shortest way from the conduction fibres.

use super::muscle::{Layer, Muscle, NODES};
use std::cmp::Reverse;
use std::collections::BinaryHeap;

/// Time at which the current reaches the end of each branch, ms after it left the bundle of His.
/// `None`: it never does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Arrivals {
    pub right: Option<f64>,
    pub left_front: Option<f64>,
    pub left_middle: Option<f64>,
    pub left_back: Option<f64>,
    /// No branch is reached: the beat starts in the muscle of the ventricles at this time.
    pub focus: Option<f64>,
}

/// Speeds in mm/ms (= m/s).
///
/// These constants and the places below were set together, once, by a search inside plausible limits, so that
/// normal conduction and the four bundle blocks meet the published criteria (README, "What was calibrated").
/// They are effective values of a coarse model, not measurements.
mod speed {
    /// Along the fibre network that lines the left and the right cavity.
    pub const NETWORK_LEFT: f64 = 1.1;
    pub const NETWORK_RIGHT: f64 = 1.23;
    /// Along a network that its own branch does not feed.
    pub const NETWORK_BACKWARDS: f64 = 0.86;
    /// Through muscle: along a layer, across the free wall, across the septum.
    pub const ALONG: f64 = 0.4;
    pub const WALL: f64 = 0.5;
    pub const SEPTUM: f64 = 0.4;
}

/// A place where a branch ends: angle and depth as in [`super::muscle::Node`], and extra time in ms.
type Site = (f64, f64, f64);
/// Left: on the front wall, in the septum and on the lower wall, as in Durrer's hearts (1970). The search
/// moved the front and the rear place further to the base than he measured.
const LEFT_FRONT: Site = (85.0, 0.33, 4.2);
const LEFT_MIDDLE: Site = (180.0, 0.29, 0.0);
const LEFT_BACK: Site = (257.0, 0.23, 6.7);
/// Right: the septum, and the free wall through the muscle band that crosses the cavity.
const RIGHT_SEPTUM: Site = (163.0, 0.53, 12.0);
const RIGHT_WALL: Site = (152.0, 0.57, 13.0);
/// Start of a reserve beat: lower septum near the tip, on the left. In life it can be anywhere below the block.
const FOCUS: Site = (230.0, 0.7, 0.0);

pub fn activate(arrivals: &Arrivals) -> Vec<f64> {
    let m = Muscle::get();
    let right_fed = arrivals.right.is_some();
    let mut time = vec![f64::INFINITY; NODES];
    let mut queue = BinaryHeap::new();
    let mut start = |layer: Layer, site: Site, at: Option<f64>| {
        let (Some(at), (angle, depth, delay)) = (at, site) else { return };
        let near = |i: &usize| {
            let n = &m.nodes[*i];
            ((n.angle - angle) / 60.0).powi(2) + (n.depth - depth).powi(2)
        };
        if let Some(i) = (0..NODES).filter(|&i| m.nodes[i].layer == layer).min_by(|a, b| near(a).total_cmp(&near(b))) {
            time[i] = time[i].min(at + delay);
            queue.push((Reverse((time[i] * 1000.0) as u64), i));
        }
    };
    start(Layer::LeftInner, LEFT_FRONT, arrivals.left_front);
    start(Layer::LeftInner, LEFT_MIDDLE, arrivals.left_middle);
    start(Layer::LeftInner, LEFT_BACK, arrivals.left_back);
    start(Layer::LeftOuter, RIGHT_SEPTUM, arrivals.right);
    start(Layer::RightInner, RIGHT_WALL, arrivals.right);
    start(Layer::LeftInner, FOCUS, arrivals.focus);

    // The network lines both cavities; the right one includes the right side of the septum. Each branch
    // has its part of the left cavity. Where the branch is silent the network is entered from its
    // neighbours, at places not made for it, and is slower.
    let cavity = |i: usize| match m.nodes[i].layer {
        Layer::LeftInner => Some(match m.nodes[i].angle {
            a if (150.0..=210.0).contains(&a) => arrivals.left_middle.is_some(),
            a if a > 210.0 && a < 345.0 => arrivals.left_back.is_some(),
            _ => arrivals.left_front.is_some(),
        }),
        Layer::RightInner => Some(right_fed),
        Layer::LeftOuter if m.nodes[i].is_right_septum() => Some(right_fed),
        _ => None,
    };
    let same_sheet = |a: usize, b: usize| {
        let (a, b) = (&m.nodes[a], &m.nodes[b]);
        a.layer == b.layer || (a.is_right_septum() && b.layer == Layer::RightInner) || (b.is_right_septum() && a.layer == Layer::RightInner)
    };
    while let Some((Reverse(key), i)) = queue.pop() {
        if key > (time[i] * 1000.0) as u64 {
            continue;
        }
        for &(to, mm) in &m.edges[i] {
            let to = to as usize;
            let speed = match (cavity(i), cavity(to)) {
                _ if !same_sheet(i, to) && (m.nodes[i].is_right_septum() || m.nodes[to].is_right_septum()) => speed::SEPTUM,
                _ if !same_sheet(i, to) => speed::WALL,
                (Some(a), Some(b)) => match (a && b, m.nodes[i].layer) {
                    (false, _) => speed::NETWORK_BACKWARDS,
                    (true, Layer::LeftInner) => speed::NETWORK_LEFT,
                    (true, _) => speed::NETWORK_RIGHT,
                },
                _ => speed::ALONG,
            };
            let at = time[i] + f64::from(mm) / speed;
            if at + 1e-9 < time[to] {
                time[to] = at;
                queue.push((Reverse((at * 1000.0) as u64), to));
            }
        }
    }
    time
}
