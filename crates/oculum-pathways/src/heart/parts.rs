//! The heart as a network: coronary arteries and what they feed, conduction system, way of the blood.
//!
//! Which artery feeds which segment: Cerqueira 2002, with the overlaps measured by Ortiz-Pérez 2008
//! (the front branch often reaches segments 12, 15 and 16). The shares inside a segment are our reading
//! of these papers, not measured numbers.

use crate::network::{Carries, Kind, Layer, Link, Mesh, Network, Part, Way};
use crate::state::{Dominance, Variants};
use Kind::{Chamber, Conduction, Muscle, Valve, Vessel};
use Mesh::{None as NoMesh, Own, Within};

const fn part(key: &'static str, name: &'static str, short: &'static str, kind: Kind, layer: Layer, mesh: Mesh, at: (f32, f32)) -> Part {
    Part { key, name, short, kind, layer, mesh, at }
}

const LAD: Mesh = Within(&["ZA-3-29"]);
const LCX: Mesh = Within(&["ZA-3-75"]);
const RCA: Mesh = Within(&["ZA-3-344"]);
const LV: Mesh = Within(&["ZA-5-8"]);
const RV: Mesh = Within(&["ZA-5-14"]);

const S: Layer = Layer::Supply;
const C: Layer = Layer::Current;
const B: Layer = Layer::Blood;

#[rustfmt::skip]
const VESSELS: [Part; 18] = [
    part("aorta", "Aorta", "Aorta", Vessel, S, Own(&["ZA-3-52"]), (48.0, 6.0)),
    part("lm", "Left main stem", "Left main", Vessel, S, Own(&["ZA-3-211"]), (58.0, 14.0)),
    part("lad-prox", "Front branch (LAD), start", "LAD start", Vessel, S, LAD, (60.0, 26.0)),
    part("s1", "First septal branch", "Septal", Vessel, S, Within(&["ZA-3-352"]), (47.0, 38.0)),
    part("d1", "First diagonal branch", "Diagonal 1", Vessel, S, NoMesh, (74.0, 42.0)),
    part("lad-mid", "Front branch (LAD), middle", "LAD middle", Vessel, S, LAD, (61.0, 46.0)),
    part("d2", "Second diagonal branch", "Diagonal 2", Vessel, S, NoMesh, (73.0, 64.0)),
    part("lad-dist", "Front branch (LAD), end", "LAD end", Vessel, S, LAD, (59.0, 74.0)),
    part("lcx-prox", "Circumflex branch, start", "LCx start", Vessel, S, LCX, (75.0, 18.0)),
    part("om1", "First marginal branch", "Marginal 1", Vessel, S, NoMesh, (87.0, 44.0)),
    part("lcx-dist", "Circumflex branch, end", "LCx end", Vessel, S, LCX, (90.0, 25.0)),
    part("rca-prox", "Right coronary artery, start", "RCA start", Vessel, S, RCA, (34.0, 15.0)),
    part("sa-artery", "Artery of the sinus node", "Sinus art.", Vessel, S, NoMesh, (18.0, 9.0)),
    part("rv-marginal", "Branch to the right ventricle", "RV branch", Vessel, S, NoMesh, (12.0, 42.0)),
    part("rca-dist", "Right coronary artery, end", "RCA end", Vessel, S, RCA, (25.0, 40.0)),
    part("pda", "Branch in the lower groove (PDA)", "PDA", Vessel, S, NoMesh, (43.0, 74.0)),
    part("pl", "Branch to the back wall", "Back wall", Vessel, S, Own(&["ZA-3-345"]), (22.0, 72.0)),
    part("av-artery", "Artery of the AV node", "AV art.", Vessel, S, NoMesh, (38.0, 54.0)),
];

/// Names and places on the plate below the vessels: the left ventricle seen from its tip.
const SEGMENTS: [(&str, &str, &str); 17] = [
    ("seg-1", "Front wall, base", "1"),
    ("seg-2", "Front septum, base", "2"),
    ("seg-3", "Lower septum, base", "3"),
    ("seg-4", "Lower wall, base", "4"),
    ("seg-5", "Back wall, base", "5"),
    ("seg-6", "Side wall, base", "6"),
    ("seg-7", "Front wall, middle", "7"),
    ("seg-8", "Front septum, middle", "8"),
    ("seg-9", "Lower septum, middle", "9"),
    ("seg-10", "Lower wall, middle", "10"),
    ("seg-11", "Back wall, middle", "11"),
    ("seg-12", "Side wall, middle", "12"),
    ("seg-13", "Front wall, near the tip", "13"),
    ("seg-14", "Septum, near the tip", "14"),
    ("seg-15", "Lower wall, near the tip", "15"),
    ("seg-16", "Side wall, near the tip", "16"),
    ("seg-17", "Tip of the heart", "17"),
];
const RIGHT_WALL: [(&str, &str, &str); 3] = [
    ("rv-base", "Right ventricle, base", "R1"),
    ("rv-middle", "Right ventricle, middle", "R2"),
    ("rv-tip", "Right ventricle, near the tip", "R3"),
];
pub const PLATE: (f32, f32) = (56.0, 112.0);

/// Keys of the muscle, in the order of the segment numbers of `muscle::Node` (1-17, 18-20).
pub fn muscle_keys() -> impl Iterator<Item = &'static str> {
    SEGMENTS.iter().chain(&RIGHT_WALL).map(|s| s.0)
}

fn segment_place(i: usize) -> (f32, f32) {
    let (radius, angle) = match i {
        0..=5 => (22.0, 90.0 + 60.0 * i as f32),
        6..=11 => (14.5, 90.0 + 60.0 * (i - 6) as f32),
        12..=15 => (7.5, 90.0 + 90.0 * (i - 12) as f32),
        _ => (0.0, 0.0),
    };
    let a = angle.to_radians();
    (PLATE.0 + radius * a.cos(), PLATE.1 - radius * a.sin())
}

#[rustfmt::skip]
const CONDUCTION: [Part; 11] = [
    part("sinus-node", "Sinus node", "Sinus node", Conduction, C, NoMesh, (22.0, 12.0)),
    part("atria-paths", "Paths through the atria", "Atria", Conduction, C, Within(&["ZA-5-5", "ZA-5-11"]), (50.0, 22.0)),
    part("av-node", "AV node", "AV node", Conduction, C, NoMesh, (44.0, 42.0)),
    part("his", "Bundle of His", "His", Conduction, C, NoMesh, (48.0, 56.0)),
    part("rbb", "Right bundle", "Right bundle", Conduction, C, NoMesh, (32.0, 76.0)),
    part("lbb", "Left bundle", "Left bundle", Conduction, C, NoMesh, (60.0, 68.0)),
    part("laf", "Front fibres of the left bundle", "Front fibres", Conduction, C, NoMesh, (80.0, 82.0)),
    part("lpf", "Rear fibres of the left bundle", "Rear fibres", Conduction, C, NoMesh, (66.0, 94.0)),
    part("lmf", "Middle fibres of the left bundle", "Middle fibres", Conduction, C, NoMesh, (84.0, 104.0)),
    part("purkinje-r", "Last fibres, right", "Right ventr.", Conduction, C, RV, (24.0, 112.0)),
    part("purkinje-l", "Last fibres, left", "Left ventr.", Conduction, C, LV, (72.0, 126.0)),
];

#[rustfmt::skip]
const BLOOD: [Part; 14] = [
    part("veins", "Veins of the body", "Body veins", Vessel, B, Own(&["ZA-4-220", "ZA-4-90"]), (14.0, 24.0)),
    part("ra", "Right atrium", "R. atrium", Chamber, B, Own(&["ZA-5-11"]), (24.0, 48.0)),
    part("tricuspid", "Tricuspid valve", "Tricuspid", Valve, B, Own(&["ZA-5-2", "ZA-5-15", "ZA-5-18"]), (24.0, 68.0)),
    part("rv", "Right ventricle", "R. ventricle", Chamber, B, Own(&["ZA-5-14"]), (28.0, 90.0)),
    part("pulmonary-valve", "Pulmonary valve", "Pulm. valve", Valve, B, Own(&["ZA-5-1", "ZA-5-7", "ZA-5-13"]), (43.0, 60.0)),
    part("pulmonary-artery", "Artery to the lungs", "Lung artery", Vessel, B, Own(&["ZA-3-335", "ZA-3-59", "ZA-3-213", "ZA-3-346"]), (41.0, 32.0)),
    part("lungs", "Lungs", "Lungs", Chamber, B, NoMesh, (52.0, 10.0)),
    part("pulmonary-veins", "Veins from the lungs", "Lung veins", Vessel, B, Own(&["ZA-4-115", "ZA-4-120", "ZA-4-175", "ZA-4-181"]), (70.0, 24.0)),
    part("la", "Left atrium", "L. atrium", Chamber, B, Own(&["ZA-5-5"]), (76.0, 46.0)),
    part("mitral", "Mitral valve", "Mitral", Valve, B, Own(&["ZA-5-10", "ZA-5-17"]), (77.0, 66.0)),
    part("lv", "Left ventricle", "L. ventricle", Chamber, B, Own(&["ZA-5-8"]), (72.0, 90.0)),
    part("aortic-valve", "Aortic valve", "Aortic valve", Valve, B, Own(&["ZA-5-6", "ZA-5-9", "ZA-5-12"]), (57.0, 76.0)),
    part("aorta-out", "Aorta to the body", "Aorta", Vessel, B, Own(&["ZA-3-52", "ZA-3-40", "ZA-3-410"]), (56.0, 112.0)),
    part("body", "Body", "Body", Chamber, B, NoMesh, (40.0, 128.0)),
];

pub fn network(variants: &Variants) -> Network {
    let mut parts = VESSELS.to_vec();
    // A dominant circumflex branch comes before the vessels it feeds: it does so in the table already.
    for (i, (key, name, short)) in SEGMENTS.iter().enumerate() {
        parts.push(part(key, name, short, Muscle, S, LV, segment_place(i)));
    }
    for (i, (key, name, short)) in RIGHT_WALL.iter().enumerate() {
        parts.push(part(key, name, short, Muscle, S, RV, (22.0 + 3.0 * i as f32, 104.0 + 10.0 * i as f32)));
    }
    parts.extend(CONDUCTION);
    parts.extend(BLOOD);

    let mut links = Vec::new();
    let mut blood = |from, to, share| links.push(Link::new(from, to, Carries::Blood, share));
    for (from, to) in [
        ("aorta", "lm"), ("lm", "lad-prox"), ("lad-prox", "s1"), ("lad-prox", "d1"), ("lad-prox", "lad-mid"),
        ("lad-mid", "d2"), ("lad-mid", "lad-dist"), ("lm", "lcx-prox"), ("lcx-prox", "om1"), ("lcx-prox", "lcx-dist"),
        ("aorta", "rca-prox"), ("rca-prox", "sa-artery"), ("rca-prox", "rv-marginal"), ("rca-prox", "rca-dist"),
    ] {
        blood(from, to, 1.0);
    }
    let (groove, back) = match variants.dominance {
        Dominance::Right => ("rca-dist", "rca-dist"),
        Dominance::Left => ("lcx-dist", "lcx-dist"),
        Dominance::Balanced => ("rca-dist", "lcx-dist"),
    };
    blood(groove, "pda", 1.0);
    blood(back, "pl", 1.0);
    blood(groove, "av-artery", 1.0);
    for (to, feeds) in [
        ("seg-1", &[("lad-prox", 0.4), ("d1", 0.6)][..]),
        ("seg-2", &[("s1", 1.0)]),
        ("seg-3", &[("pda", 0.7), ("s1", 0.3)]),
        ("seg-4", &[("pda", 0.6), ("pl", 0.4)]),
        ("seg-5", &[("lcx-dist", 0.6), ("pl", 0.4)]),
        ("seg-6", &[("om1", 1.0)]),
        ("seg-7", &[("d1", 0.5), ("lad-mid", 0.5)]),
        ("seg-8", &[("lad-mid", 0.7), ("s1", 0.3)]),
        ("seg-9", &[("pda", 0.6), ("lad-mid", 0.4)]),
        ("seg-10", &[("pda", 0.7), ("pl", 0.3)]),
        ("seg-11", &[("lcx-dist", 0.6), ("pl", 0.4)]),
        ("seg-12", &[("om1", 0.6), ("d1", 0.4)]),
        ("seg-13", &[("lad-dist", 1.0)]),
        ("seg-14", &[("lad-dist", 1.0)]),
        ("seg-15", &[("lad-dist", 0.5), ("pda", 0.5)]),
        ("seg-16", &[("lad-dist", 0.3), ("d2", 0.3), ("lcx-dist", 0.4)]),
        ("seg-17", &[("lad-dist", 1.0)]),
        ("rv-base", &[("rca-prox", 0.5), ("rv-marginal", 0.5)]),
        ("rv-middle", &[("rv-marginal", 0.8), ("lad-mid", 0.2)]),
        ("rv-tip", &[("rv-marginal", 0.5), ("lad-dist", 0.5)]),
        // Conduction tissue. Full second supplies for the bundle of His and the rear fibres (Frink 1973).
        ("sinus-node", &[("sa-artery", 1.0)]),
        ("av-node", &[("av-artery", 1.0)]),
        ("his", &[("av-artery", 1.0), ("s1", 1.0)]),
        ("rbb", &[("s1", 1.0)]),
        ("laf", &[("s1", 1.0)]),
        ("lpf", &[("av-artery", 1.0), ("s1", 1.0)]),
        // Way of the blood through the heart.
        ("ra", &[("veins", 1.0)]),
        ("tricuspid", &[("ra", 1.0)]),
        ("rv", &[("tricuspid", 1.0)]),
        ("pulmonary-valve", &[("rv", 1.0)]),
        ("pulmonary-artery", &[("pulmonary-valve", 1.0)]),
        ("lungs", &[("pulmonary-artery", 1.0)]),
        ("pulmonary-veins", &[("lungs", 1.0)]),
        ("la", &[("pulmonary-veins", 1.0)]),
        ("mitral", &[("la", 1.0)]),
        ("lv", &[("mitral", 1.0)]),
        ("aortic-valve", &[("lv", 1.0)]),
        ("aorta-out", &[("aortic-valve", 1.0)]),
        ("body", &[("aorta-out", 1.0)]),
    ] {
        for &(from, share) in feeds {
            blood(from, to, share);
        }
    }
    if variants.collaterals {
        // Each full enough for rest: a quarter of the reserve and a little more (see `supply`).
        for (from, to) in [("lad-mid", "pda"), ("lad-mid", "pl"), ("lad-mid", "av-artery"), ("rca-dist", "lad-mid"), ("rca-dist", "lad-dist"), ("rca-dist", "d2")] {
            links.push(Link { way: Way::BypassBehind, ..Link::new(from, to, Carries::Blood, 0.3) });
        }
    }
    let mut current = |from, to| links.push(Link::new(from, to, Carries::Current, 1.0));
    for (from, to) in [
        ("sinus-node", "atria-paths"), ("atria-paths", "av-node"), ("av-node", "his"), ("his", "rbb"), ("his", "lbb"),
        // The middle fibres join both others: either is enough.
        ("lbb", "laf"), ("lbb", "lpf"), ("laf", "lmf"), ("lpf", "lmf"),
        ("rbb", "purkinje-r"), ("laf", "purkinje-l"), ("lpf", "purkinje-l"), ("lmf", "purkinje-l"),
    ] {
        current(from, to);
    }
    Network { parts, links }
}
