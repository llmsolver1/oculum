//! The ventricles as two closed bodies of muscle, and what each point of their surface adds to a lead.
//!
//! For muscle of even conductivity the current sources inside it can be replaced by its surface:
//! dipole = -∮ Vm · n dS. Points inside need no values, resting or fully active muscle gives exactly
//! zero, and a wall that differs from its neighbours gives the injury current by itself.
//!
//! Frame: x to the left of the person, y down, z to the front; mm, origin in the middle of the left ventricle.

use std::sync::OnceLock;

pub type V3 = [f64; 3];

pub fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
pub fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
pub fn scale(a: V3, k: f64) -> V3 {
    [a[0] * k, a[1] * k, a[2] * k]
}
pub fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
pub fn norm(a: V3) -> f64 {
    dot(a, a).sqrt()
}
pub fn unit(a: V3) -> V3 {
    scale(a, 1.0 / norm(a))
}

/// Steps from base to apex and around the left ventricle, and across the free wall of the right one.
pub const RINGS: usize = 10;
pub const AROUND: usize = 24;
pub const ACROSS: usize = 10;
/// Rings that the right ventricle reaches down.
pub const RIGHT_RINGS: usize = 8;

const LEFT_NODES: usize = (RINGS + 1) * AROUND;
const RIGHT_NODES: usize = (RIGHT_RINGS + 1) * (ACROSS + 1);
pub const NODES: usize = 2 * LEFT_NODES + 2 * RIGHT_NODES;

/// Left ventricle: inner radius and length for 130 ml, wall 9 mm (`oculum-physiology`, resting heart).
const INNER_RADIUS: f64 = 26.0;
const INNER_LENGTH: f64 = 82.0;
const WALL: f64 = 9.0;
const APEX_WALL: f64 = 6.0;
/// Right ventricle: width of its cavity at the base and thickness of its free wall.
const RIGHT_CAVITY: f64 = 21.0;
const RIGHT_WALL: f64 = 3.6;

/// The right ventricle meets the left at these angles: the septum lies between them.
const SEPTUM: (f64, f64) = (120.0, 240.0);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layer {
    /// Lining of the left ventricle.
    LeftInner,
    /// Outside of the left ventricle; on the septum the side that faces the right ventricle.
    LeftOuter,
    RightInner,
    RightOuter,
}

#[derive(Clone, Debug)]
pub struct Node {
    pub at: V3,
    pub layer: Layer,
    /// 1-17 of the left ventricle, 18-20 the free wall of the right: base, middle, tip.
    pub segment: u8,
    /// Around the left ventricle: 0 side wall, 90 front wall, 180 septum, 270 lower wall.
    pub angle: f64,
    /// 0 at the base, 1 at the apex.
    pub depth: f64,
    /// Outward area of the body's surface that belongs to this point.
    pub area: V3,
}

impl Node {
    pub fn is_inner(&self) -> bool {
        matches!(self.layer, Layer::LeftInner | Layer::RightInner)
    }
    pub fn is_right(&self) -> bool {
        self.segment > 17
    }
    /// On the side of the septum that belongs to the right ventricle.
    pub fn is_right_septum(&self) -> bool {
        self.layer == Layer::LeftOuter && in_septum(self.angle) && self.depth <= RIGHT_RINGS as f64 / RINGS as f64
    }
}

fn in_septum(angle: f64) -> bool {
    angle > SEPTUM.0 - 1.0 && angle < SEPTUM.1 + 1.0
}

pub struct Muscle {
    pub nodes: Vec<Node>,
    /// Neighbours with distance in mm.
    pub edges: Vec<Vec<(u16, f32)>>,
}

/// Axes of the left ventricle: to the apex, to the front wall, to the side wall.
///
/// Long axis: 36.7° in the frontal and 50.6° in the transverse plane. In 94 healthy adults these are
/// 38 ± 10° and 46 ± 7° (Engblom 2005). The roll around it puts the right ventricle to the right and front.
pub fn axes() -> (V3, V3, V3) {
    let long = unit([1.0, 36.7f64.to_radians().tan(), 50.6f64.to_radians().tan()]);
    let right = [-1.0, 0.0, 0.0];
    let septum = unit(sub(right, scale(long, dot(right, long))));
    let front = unit(cross(long, septum));
    let a = 11.4f64.to_radians();
    let (septum, front) = (add(scale(septum, a.cos()), scale(front, a.sin())), add(scale(front, a.cos()), scale(septum, -a.sin())));
    (long, front, scale(septum, -1.0))
}

pub fn segment_of(angle: f64, depth: f64) -> u8 {
    let turn = |from: f64, step: f64| (((angle - from).rem_euclid(360.0)) / step) as u8;
    // Six walls anticlockwise from the front wall (60-120°), four near the apex from 45-135°.
    match depth {
        d if d < 0.34 => 1 + turn(60.0, 60.0),
        d if d < 0.67 => 7 + turn(60.0, 60.0),
        d if d < 0.93 => 13 + turn(45.0, 90.0),
        _ => 17,
    }
}

fn left_point(ring: usize, step: usize, outer: bool) -> V3 {
    let (long, front, side) = axes();
    let t = ring as f64 / RINGS as f64;
    // From just below the widest part to the pole of an ellipsoid.
    let a = (10.0 + 80.0 * t).to_radians();
    let (r, l) = if outer { (INNER_RADIUS + WALL, INNER_LENGTH + APEX_WALL) } else { (INNER_RADIUS, INNER_LENGTH) };
    let phi = (step as f64 * 360.0 / AROUND as f64).to_radians();
    let radius = if ring == RINGS { 0.0 } else { r * a.cos() };
    let along = l * a.sin() - 45.0;
    let around = add(scale(side, phi.cos()), scale(front, phi.sin()));
    add(scale(long, along), scale(around, radius))
}

fn right_point(ring: usize, k: usize, outer: bool) -> (V3, f64) {
    let s = k as f64 / ACROSS as f64;
    let angle = SEPTUM.0 + s * (SEPTUM.1 - SEPTUM.0);
    let (long, front, side) = axes();
    let t = ring as f64 / RINGS as f64;
    let a = (10.0 + 80.0 * t).to_radians();
    let phi = angle.to_radians();
    let narrow = 1.0 - (ring as f64 / RIGHT_RINGS as f64).powi(2);
    let bulge = RIGHT_CAVITY * (std::f64::consts::PI * s).sin() * narrow.max(0.0) + if outer { RIGHT_WALL } else { 0.0 };
    let radius = (INNER_RADIUS + WALL) * a.cos() + bulge;
    // The outflow tract rises above the base at the front.
    let rise = 18.0 * (1.0 - s) * (1.0 - t).powi(3);
    let along = (INNER_LENGTH + APEX_WALL) * a.sin() - 45.0 - rise;
    (add(scale(long, along), scale(add(scale(side, phi.cos()), scale(front, phi.sin())), radius)), angle)
}

pub fn left(ring: usize, step: usize, outer: bool) -> usize {
    let ring_nodes = ring * AROUND + step % AROUND;
    if outer { LEFT_NODES + ring_nodes } else { ring_nodes }
}

pub fn right(ring: usize, k: usize, outer: bool) -> usize {
    2 * LEFT_NODES + if outer { RIGHT_NODES } else { 0 } + ring * (ACROSS + 1) + k
}

/// Adds a four-cornered face, seen clockwise from outside, to the areas of its corners.
fn face(nodes: &mut [Node], c: [usize; 4]) {
    let p = c.map(|i| nodes[i].at);
    for tri in [[0, 2, 1], [0, 3, 2]] {
        let area = scale(cross(sub(p[tri[1]], p[tri[0]]), sub(p[tri[2]], p[tri[0]])), 0.5 / 3.0);
        for i in tri {
            nodes[c[i]].area = add(nodes[c[i]].area, area);
        }
    }
}

fn link(edges: &mut [Vec<(u16, f32)>], nodes: &[Node], a: usize, b: usize) {
    if a != b && !edges[a].iter().any(|e| e.0 as usize == b) {
        let d = norm(sub(nodes[a].at, nodes[b].at)) as f32;
        edges[a].push((b as u16, d));
        edges[b].push((a as u16, d));
    }
}

impl Muscle {
    pub fn get() -> &'static Self {
        static MUSCLE: OnceLock<Muscle> = OnceLock::new();
        MUSCLE.get_or_init(Self::build)
    }

    fn build() -> Self {
        let mut nodes = Vec::with_capacity(NODES);
        for outer in [false, true] {
            for ring in 0..=RINGS {
                for step in 0..AROUND {
                    let (angle, depth) = (step as f64 * 360.0 / AROUND as f64, ring as f64 / RINGS as f64);
                    let layer = if outer { Layer::LeftOuter } else { Layer::LeftInner };
                    nodes.push(Node { at: left_point(ring, step, outer), layer, segment: segment_of(angle, depth), angle, depth, area: [0.0; 3] });
                }
            }
        }
        for outer in [false, true] {
            for ring in 0..=RIGHT_RINGS {
                for k in 0..=ACROSS {
                    let (at, angle) = right_point(ring, k, outer);
                    let layer = if outer { Layer::RightOuter } else { Layer::RightInner };
                    let segment = 18 + (3 * ring / (RIGHT_RINGS + 1)) as u8;
                    nodes.push(Node { at, layer, segment, angle, depth: ring as f64 / RINGS as f64, area: [0.0; 3] });
                }
            }
        }
        // Corners in one sense for the outer sheet, the other for the inner; edges close the body.
        for ring in 0..RINGS {
            for step in 0..AROUND {
                let q = |outer| [left(ring, step, outer), left(ring + 1, step, outer), left(ring + 1, step + 1, outer), left(ring, step + 1, outer)];
                let [a, b, c, d] = q(true);
                face(&mut nodes, [a, d, c, b]);
                face(&mut nodes, q(false));
            }
        }
        for step in 0..AROUND {
            face(&mut nodes, [left(0, step, true), left(0, step, false), left(0, step + 1, false), left(0, step + 1, true)]);
        }
        for ring in 0..RIGHT_RINGS {
            for k in 0..ACROSS {
                let q = |outer| [right(ring, k, outer), right(ring + 1, k, outer), right(ring + 1, k + 1, outer), right(ring, k + 1, outer)];
                let [a, b, c, d] = q(true);
                face(&mut nodes, [a, d, c, b]);
                face(&mut nodes, q(false));
            }
            face(&mut nodes, [right(ring, 0, true), right(ring + 1, 0, true), right(ring + 1, 0, false), right(ring, 0, false)]);
            face(&mut nodes, [right(ring, ACROSS, true), right(ring, ACROSS, false), right(ring + 1, ACROSS, false), right(ring + 1, ACROSS, true)]);
        }
        for k in 0..ACROSS {
            face(&mut nodes, [right(0, k, true), right(0, k, false), right(0, k + 1, false), right(0, k + 1, true)]);
            let r = RIGHT_RINGS;
            face(&mut nodes, [right(r, k, true), right(r, k + 1, true), right(r, k + 1, false), right(r, k, false)]);
        }

        let mut edges = vec![Vec::new(); nodes.len()];
        for outer in [false, true] {
            for ring in 0..=RINGS {
                for step in 0..AROUND {
                    let a = left(ring, step, outer);
                    link(&mut edges, &nodes, a, left(ring, step + 1, outer));
                    if ring < RINGS {
                        for to in [step, step + 1, step + AROUND - 1] {
                            link(&mut edges, &nodes, a, left(ring + 1, to, outer));
                        }
                    }
                    if !outer {
                        link(&mut edges, &nodes, a, left(ring, step, true));
                    }
                }
            }
            for ring in 0..=RIGHT_RINGS {
                for k in 0..=ACROSS {
                    let a = right(ring, k, outer);
                    if k < ACROSS {
                        link(&mut edges, &nodes, a, right(ring, k + 1, outer));
                    }
                    if ring < RIGHT_RINGS {
                        for to in k.saturating_sub(1)..=(k + 1).min(ACROSS) {
                            link(&mut edges, &nodes, a, right(ring + 1, to, outer));
                        }
                    }
                    if !outer {
                        link(&mut edges, &nodes, a, right(ring, k, true));
                    }
                }
            }
        }
        // Where the free wall of the right ventricle grows out of the left.
        for ring in 0..=RIGHT_RINGS {
            for (k, angle) in [(0, SEPTUM.0), (ACROSS, SEPTUM.1)] {
                let step = (angle / 360.0 * AROUND as f64).round() as usize;
                link(&mut edges, &nodes, right(ring, k, false), left(ring, step, true));
            }
        }
        for k in 0..=ACROSS {
            let angle = SEPTUM.0 + k as f64 / ACROSS as f64 * (SEPTUM.1 - SEPTUM.0);
            let step = (angle / 360.0 * AROUND as f64).round() as usize;
            link(&mut edges, &nodes, right(RIGHT_RINGS, k, false), left(RIGHT_RINGS, step, true));
        }
        Self { nodes, edges }
    }
}

/// The twelve leads in the usual order.
pub const LEADS: [&str; 12] = ["I", "II", "III", "aVR", "aVL", "aVF", "V1", "V2", "V3", "V4", "V5", "V6"];

/// Lead vectors for a dipole in the middle of the heart (Dower 1980), turned into our frame (z to the front).
pub const LEAD_VECTORS: [V3; 12] = [
    [0.632, -0.235, -0.059],
    [0.235, 1.066, 0.132],
    [-0.397, 1.301, 0.191],
    [-0.434, -0.415, -0.037],
    [0.515, -0.768, -0.125],
    [-0.081, 1.184, 0.162],
    [-0.515, 0.157, 0.917],
    [0.044, 0.164, 1.387],
    [0.882, 0.098, 1.277],
    [1.213, 0.127, 0.601],
    [1.125, 0.127, 0.086],
    [0.831, 0.076, -0.230],
];

/// Distance of the chest electrodes from the middle of the left ventricle, mm.
const CHEST: [f64; 6] = [94.0, 86.0, 83.0, 83.0, 90.0, 101.0];

/// What 1 mV at a point adds to a lead, before the common scale: one row per lead.
///
/// Limb electrodes are far away and see only the dipole. A chest electrode is near: it sees each
/// piece of surface under its own angle (inverse square), so the wall below it counts more. Far away
/// both are the same.
pub fn lead_weights() -> &'static Vec<Vec<f64>> {
    static WEIGHTS: OnceLock<Vec<Vec<f64>>> = OnceLock::new();
    WEIGHTS.get_or_init(|| {
        let nodes = &Muscle::get().nodes;
        LEAD_VECTORS
            .iter()
            .enumerate()
            .map(|(lead, &v)| match lead.checked_sub(6) {
                None => nodes.iter().map(|n| -dot(v, n.area)).collect(),
                Some(chest) => {
                    let (far, strength) = (CHEST[chest], norm(v));
                    let electrode = scale(v, far / strength);
                    let mut row: Vec<f64> = nodes
                        .iter()
                        .map(|n| {
                            let r = sub(electrode, n.at);
                            -strength * far * far * dot(r, n.area) / norm(r).powi(3)
                        })
                        .collect();
                    // The angles of a closed body add up to zero; coarse faces leave a small rest.
                    let rest: f64 = row.iter().sum();
                    let total: f64 = row.iter().map(|w| w.abs()).sum();
                    row.iter_mut().for_each(|w| *w -= rest * w.abs() / total);
                    row
                }
            })
            .collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_bodies_are_closed_and_face_outwards() {
        let m = Muscle::get();
        assert_eq!(m.nodes.len(), NODES);
        for right in [false, true] {
            let body: Vec<_> = m.nodes.iter().filter(|n| n.is_right() == right).collect();
            let sum = body.iter().fold([0.0; 3], |a, n| add(a, n.area));
            assert!(norm(sum) < 1e-6, "open by {sum:?}");
            // Volume by the divergence theorem: positive when faces point out.
            let volume = body.iter().map(|n| dot(n.at, n.area)).sum::<f64>() / 3.0;
            assert!(volume > 10_000.0, "volume {volume} mm3");
        }
    }

    #[test]
    fn muscle_in_one_state_gives_no_signal() {
        for row in lead_weights() {
            assert!(row.iter().sum::<f64>().abs() < 1e-6);
        }
    }

    #[test]
    fn walls_lie_where_they_should() {
        let (long, front, side) = axes();
        assert!(long.iter().all(|&c| c > 0.3), "apex to the left, down and front: {long:?}");
        assert!(front[1] < -0.5 && front[2] > 0.3, "front wall up and to the front: {front:?}");
        assert!(side[0] > 0.6 && side[2] < 0.0, "side wall to the left and back: {side:?}");
        assert_eq!([90.0, 150.0, 210.0, 270.0, 330.0, 30.0].map(|a| segment_of(a, 0.1)), [1, 2, 3, 4, 5, 6]);
        assert_eq!([90.0, 180.0, 270.0, 0.0].map(|a| segment_of(a, 0.8)), [13, 14, 15, 16]);
    }
}
