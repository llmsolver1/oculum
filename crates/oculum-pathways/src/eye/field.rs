//! The field of view cut into cells. Each cell sends its signal along its own way through the network.

use crate::network::Network;
use oculum_vision::{FieldModel, MonocularEye, Scotoma, SectorDefect, Vec2};

/// Borders of the zones, degrees from the fixation point: macula, arch, middle, outermost part.
/// Macula: sparing after a stroke reaches up to 10° (Horton 2021). Arch: from the macula to just beyond
/// the disc. Outermost: only the eye on that side sees it, beyond about 60°.
pub const ZONES: [f64; 5] = [0.0, 7.0, 20.0, 60.0, 110.0];

/// One piece of the field of one eye.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cell {
    /// 0 right, 1 left.
    pub eye: usize,
    /// In the upper half of the field.
    pub upper: bool,
    /// On the right side of the field.
    pub right: bool,
    /// 0-3, see [`ZONES`].
    pub zone: usize,
}

impl Cell {
    pub fn all() -> impl Iterator<Item = Self> {
        (0..2).flat_map(|eye| {
            [(true, true), (true, false), (false, false), (false, true)]
                .into_iter()
                .flat_map(move |(upper, right)| (0..4).map(move |zone| Self { eye, upper, right, zone }))
                .filter(|c| c.zone < 3 || c.temporal())
        })
    }

    /// On the side of the temple: falls on the nasal half of the retina, whose fibres cross.
    pub fn temporal(&self) -> bool {
        self.right == (self.eye == 0)
    }

    /// Light cells and inner retina of this cell. The arteries divide at the disc, not at the fovea:
    /// the retina between the two belongs to the temporal branches.
    pub fn retina(&self, network: &Network) -> [String; 2] {
        let eye = ["r", "l"][self.eye];
        let temporal_retina = !self.temporal() || self.zone < 2;
        let (side, half) = (if temporal_retina { "t" } else { "n" }, if self.upper { "l" } else { "u" });
        let macula = format!("inner-m-{eye}");
        let inner = if self.zone == 0 && network.index(&macula).is_some() { macula } else { format!("inner-{half}{side}-{eye}") };
        [format!("outer-{side}-{eye}"), inner]
    }

    /// From the retina to the tract: the part of the way that also drives the pupil.
    pub fn front(&self, network: &Network) -> Vec<String> {
        let eye = ["r", "l"][self.eye];
        let half = if self.upper { "l" } else { "u" };
        let bundle = match self.zone {
            0 => "m",
            _ if self.temporal() && self.zone >= 2 => "n",
            _ => half,
        };
        let mut way = self.retina(network).to_vec();
        way.extend([format!("fib-{bundle}-{eye}"), format!("disc-{half}-{eye}"), format!("nerve-{eye}"), format!("junction-{eye}")]);
        way.push(if self.temporal() { "crossing".into() } else { format!("side-{eye}") });
        way.push(format!("tract-{}", self.brain()));
        way
    }

    /// Side of the brain that sees this cell: the opposite one.
    pub fn brain(&self) -> &'static str {
        if self.right { "l" } else { "r" }
    }

    pub fn back(&self) -> Vec<String> {
        let (brain, half) = (self.brain(), if self.upper { "l" } else { "u" });
        let cortex = match self.zone {
            0 => "v1-tip",
            3 => "v1-front",
            _ if self.upper => "v1-l",
            _ => "v1-u",
        };
        vec![format!("lgn-{brain}"), format!("rad-{half}-{brain}"), format!("{cortex}-{brain}")]
    }

    pub fn way(&self, network: &Network) -> Vec<String> {
        [self.front(network), self.back()].concat()
    }

    /// What passes along these parts, 0-1.
    pub fn passes(network: &Network, left: &[f64], way: &[String]) -> f64 {
        way.iter().map(|key| network.index(key).map_or(0.0, |i| left[i])).product()
    }

    pub fn seen(&self, network: &Network, left: &[f64]) -> f64 {
        let own = Self::passes(network, left, &self.way(network));
        // In front of the chiasm, at the junction, crossing fibres of the other eye run close by.
        // A lesion there also takes the upper outer part of its field (Karanjia 1999). They need not
        // make a loop into the nerve for this (Horton 2020).
        let near = format!("junction-{}", ["l", "r"][self.eye]);
        let shared = if self.temporal() && self.upper { network.index(&near).map_or(1.0, |i| left[i]) } else { 1.0 };
        own * shared
    }
}

/// Quadrants anticlockwise from the upper right one.
fn quadrant(c: &Cell) -> usize {
    match (c.upper, c.right) {
        (true, true) => 0,
        (true, false) => 1,
        (false, false) => 2,
        (false, true) => 3,
    }
}

/// Turns the lost cells into as few sectors as possible: fewer seams, and one shape for one defect.
pub fn model(eye: MonocularEye, cells: &[(Cell, f64)]) -> FieldModel {
    let mine = usize::from(eye == MonocularEye::OS);
    let mut lost = [[None; 4]; 4];
    for (c, seen) in cells.iter().filter(|c| c.0.eye == mine) {
        lost[c.zone][quadrant(c)] = Some(1.0 - seen);
    }
    let mut model = FieldModel::empty("pathways", eye, 2026.0);
    let mut done = [[false; 4]; 4];
    while let Some(sector) = largest(&lost, &mut done) {
        model.sectors.push(sector);
    }
    // The bundle of the macula also carries the strip between the fixation point and the blind spot.
    let mid = (0..4).filter_map(|q| lost[0][q]).fold(1.0, f64::min);
    let arch = (0..4).filter_map(|q| lost[1][q]).fold(0.0, f64::max);
    if mid > arch + 0.05 {
        let to_disc = if mine == 0 { 1.0 } else { -1.0 };
        model.scotomas.push(Scotoma::simple("strip-to-disc", 9.0 * to_disc, -0.7, 8.0, 5.0, mid, 1.5));
    }
    model
}

fn largest(lost: &[[Option<f64>; 4]; 4], done: &mut [[bool; 4]; 4]) -> Option<SectorDefect> {
    let mut best: Option<(usize, usize, usize, usize, usize, f64)> = None;
    for z0 in 0..4 {
        for z1 in z0..4 {
            for q in 0..4 {
                for n in 1..=4 {
                    let field = || (z0..=z1).flat_map(move |z| (0..n).map(move |k| (z, (q + k) % 4)));
                    let Some(depth) = field().find_map(|(z, k)| lost[z][k]) else { continue };
                    if depth < 0.02 {
                        continue;
                    }
                    // Every quadrant needs a cell of its own: the outermost zone has none on the nasal side.
                    if (0..n).any(|k| (z0..=z1).all(|z| lost[z][(q + k) % 4].is_none())) {
                        continue;
                    }
                    // Cells of the same depth. Complete loss may be covered twice, partial loss not.
                    let same = field().all(|(z, k)| lost[z][k].is_none_or(|d| (d - depth).abs() < 1e-6) && (!done[z][k] || depth > 0.999));
                    let fresh = field().filter(|&(z, k)| lost[z][k].is_some() && !done[z][k]).count();
                    if same && fresh > best.map_or(0, |b| b.0) {
                        best = Some((fresh, z0, z1, q, n, depth));
                    }
                }
            }
        }
    }
    let (_, z0, z1, q, n, depth) = best?;
    for ring in &mut done[z0..=z1] {
        for k in 0..n {
            ring[(q + k) % 4] = true;
        }
    }
    Some(SectorDefect {
        id: "way",
        apex: Vec2::new(0.0, 0.0),
        start_deg: 90.0 * q as f64,
        end_deg: 90.0 * (q + n) as f64,
        inner_radius: ZONES[z0],
        // The last zone, and the third where nothing lies beyond it, end with the field itself.
        radius: if z1 == 3 || (z1 == 2 && (0..n).all(|k| lost[3][(q + k) % 4].is_none())) { 200.0 } else { ZONES[z1 + 1] },
        depth,
        feather: 0.8,
        kind: None,
        label: None,
    })
}
