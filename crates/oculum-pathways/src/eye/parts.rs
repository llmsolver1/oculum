//! The way of seeing as a network: arteries of the eye and of the visual cortex, nerve fibres, pupil path.
//!
//! Arteries: Hayreh 2004 (ciliary arteries), Birol 2007 (choroid feeds the light cells), Horton 2021
//! (two arteries at the tip of the occipital lobe). Fibres: Garway-Heath 2000, Horton 1991, Barton 2005.

use crate::network::{Carries, Kind, Layer, Link, Mesh, Network, Part, Way};
use crate::state::Variants;
use Kind::{Brain, Nerve, Pupil, Retina, Vessel};
use Mesh::{None as NoMesh, Own, Within};

const S: Layer = Layer::Supply;
const G: Layer = Layer::Signal;
const P: Layer = Layer::Pupil;

/// One line for each side: the right side is the mirror image of the left on the map.
macro_rules! both {
    ($($stem:literal, $name:literal, $short:literal, $kind:expr, $layer:expr, $right:expr, $left:expr, $x:literal, $y:literal;)*) => {
        [$(
            Part { key: concat!($stem, "-r"), name: concat!($name, ", right"), short: $short, kind: $kind, layer: $layer, mesh: $right, at: (100.0 - $x, $y) },
            Part { key: concat!($stem, "-l"), name: concat!($name, ", left"), short: $short, kind: $kind, layer: $layer, mesh: $left, at: ($x, $y) },
        )*]
    };
}

// Places are given for the left side of the person, which is on the left: one looks from behind and above.
const PARTS: [Part; 74] = both! {
    "eca", "External carotid artery", "Ext. carotid", Vessel, S, Own(&["ZA-3-129"]), Own(&["ZA-3-128"]), 8.0, 6.0;
    "ica", "Internal carotid artery", "Int. carotid", Vessel, S, Own(&["ZA-3-181"]), Own(&["ZA-3-180"]), 40.0, 6.0;
    "oa", "Ophthalmic artery", "Ophthalmic", Vessel, S, Own(&["ZA-3-261"]), Own(&["ZA-3-260"]), 26.0, 17.0;
    "cra", "Central retinal artery", "Central", Vessel, S, Own(&["ZA-3-74"]), Own(&["ZA-3-73"]), 26.0, 30.0;
    "a-ut", "Upper temporal branch", "Upper temp.", Vessel, S, NoMesh, NoMesh, 18.0, 56.0;
    "a-un", "Upper nasal branch", "Upper nas.", Vessel, S, NoMesh, NoMesh, 34.0, 56.0;
    "a-lt", "Lower temporal branch", "Lower temp.", Vessel, S, NoMesh, NoMesh, 9.0, 88.0;
    "a-ln", "Lower nasal branch", "Lower nas.", Vessel, S, NoMesh, NoMesh, 43.0, 88.0;
    "pca-t", "Ciliary arteries, temporal side", "Ciliary t.", Vessel, S, Within(&["ZA-3-356"]), Within(&["ZA-3-355"]), 7.0, 31.0;
    "pca-n", "Ciliary arteries, nasal side", "Ciliary n.", Vessel, S, Within(&["ZA-3-356"]), Within(&["ZA-3-355"]), 45.0, 31.0;
    "ring-u", "Vessel ring at the optic disc, upper half", "Ring up", Vessel, S, NoMesh, NoMesh, 17.0, 43.0;
    "ring-l", "Vessel ring at the optic disc, lower half", "Ring low", Vessel, S, NoMesh, NoMesh, 35.0, 43.0;
    "mca", "Middle cerebral artery", "Mid. cerebral", Vessel, S, Own(&["ZA-3-241", "ZA-3-243"]), Own(&["ZA-3-240", "ZA-3-242"]), 13.0, 108.0;
    "pca", "Posterior cerebral artery", "Post. cerebral", Vessel, S, Own(&["ZA-3-295"]), Own(&["ZA-3-294"]), 36.0, 108.0;

    "outer-t", "Light cells, temporal", "Light c. t.", Retina, S, Within(&["ZA-12-31"]), Within(&["ZA-12-30"]), 4.0, 64.0;
    "outer-n", "Light cells, nasal", "Light c. n.", Retina, S, Within(&["ZA-12-31"]), Within(&["ZA-12-30"]), 46.0, 64.0;
    "inner-ut", "Inner retina, upper temporal", "UT", Retina, S, Within(&["ZA-12-31"]), Within(&["ZA-12-30"]), 19.0, 66.0;
    "inner-un", "Inner retina, upper nasal", "UN", Retina, S, Within(&["ZA-12-31"]), Within(&["ZA-12-30"]), 32.0, 66.0;
    "inner-lt", "Inner retina, lower temporal", "LT", Retina, S, Within(&["ZA-12-31"]), Within(&["ZA-12-30"]), 19.0, 76.0;
    "inner-ln", "Inner retina, lower nasal", "LN", Retina, S, Within(&["ZA-12-31"]), Within(&["ZA-12-30"]), 32.0, 76.0;

    "fib-u", "Fibre bundle above the macula", "Upper arch", Nerve, G, Within(&["ZA-12-31"]), Within(&["ZA-12-30"]), 9.0, 6.0;
    "fib-m", "Fibre bundle of the macula", "Macula", Nerve, G, Within(&["ZA-12-31"]), Within(&["ZA-12-30"]), 9.0, 14.0;
    "fib-l", "Fibre bundle below the macula", "Lower arch", Nerve, G, Within(&["ZA-12-31"]), Within(&["ZA-12-30"]), 9.0, 22.0;
    "fib-n", "Nasal fibres", "Nasal", Nerve, G, Within(&["ZA-12-31"]), Within(&["ZA-12-30"]), 42.0, 6.0;
    "disc-u", "Optic disc, upper half", "Disc up", Nerve, G, NoMesh, NoMesh, 27.0, 11.0;
    "disc-l", "Optic disc, lower half", "Disc low", Nerve, G, NoMesh, NoMesh, 27.0, 20.0;
    "nerve", "Optic nerve", "Optic nerve", Nerve, G, Own(&["ZA-15-162"]), Own(&["ZA-15-161"]), 32.0, 34.0;
    "junction", "Optic nerve where it meets the chiasm", "Junction", Nerve, G, Within(&["ZA-15-162", "ZA-15-160"]), Within(&["ZA-15-161", "ZA-15-159"]), 36.0, 46.0;
    "side", "Chiasm, outer side", "Outer side", Nerve, G, Within(&["ZA-15-160"]), Within(&["ZA-15-159"]), 26.0, 54.0;
    "tract", "Optic tract", "Tract", Nerve, G, Own(&["ZA-15-164"]), Own(&["ZA-15-163"]), 31.0, 70.0;
    "lgn", "Lateral geniculate body", "Geniculate", Brain, G, Own(&["ZA-6-102"]), Own(&["ZA-6-101"]), 24.0, 82.0;
    "rad-u", "Visual radiation, upper part", "Upper rad.", Brain, G, NoMesh, NoMesh, 35.0, 96.0;
    "rad-l", "Visual radiation, lower part (Meyer's loop)", "Lower rad.", Brain, G, NoMesh, NoMesh, 10.0, 96.0;
    "v1-u", "Visual cortex, upper bank", "Cortex up", Brain, G, Within(&["ZA-6-24", "ZA-6-52"]), Within(&["ZA-6-23", "ZA-6-51"]), 40.0, 112.0;
    "v1-l", "Visual cortex, lower bank", "Cortex low", Brain, G, Within(&["ZA-6-24", "ZA-6-118"]), Within(&["ZA-6-23", "ZA-6-117"]), 13.0, 112.0;
    "v1-front", "Visual cortex, front end", "Cortex front", Brain, G, Within(&["ZA-6-24"]), Within(&["ZA-6-23"]), 27.0, 120.0;
    "v1-tip", "Visual cortex, tip of the lobe", "Cortex tip", Brain, G, Within(&["ZA-6-155"]), Within(&["ZA-6-154"]), 37.0, 132.0;
};

const CROSSING: Part = Part {
    key: "crossing", name: "Chiasm, middle: crossing fibres", short: "Crossing", kind: Nerve, layer: G,
    mesh: Within(&["ZA-15-159", "ZA-15-160"]), at: (50.0, 57.0),
};

const PUPIL: [Part; 8] = both! {
    "pretectal", "Pretectal nuclei", "Pretectal", Brain, P, NoMesh, NoMesh, 30.0, 48.0;
    "pupil-nucleus", "Pupil nucleus of the third nerve", "Pupil nucl.", Brain, P, Own(&["ZA-6-3"]), Own(&["ZA-6-2"]), 30.0, 76.0;
    "third", "Third nerve", "Third nerve", Nerve, P, Own(&["ZA-15-154"]), Own(&["ZA-15-153"]), 22.0, 100.0;
    "iris", "Muscle that narrows the pupil", "Pupil", Pupil, P, Within(&["ZA-12-17"]), Within(&["ZA-12-16"]), 16.0, 124.0;
};

const CILIORETINAL: [Part; 4] = both! {
    "cilio", "Artery from the ciliary arteries to the macula", "Cilioret.", Vessel, S, NoMesh, NoMesh, 12.0, 50.0;
    "inner-m", "Inner retina, macula", "M", Retina, S, Within(&["ZA-12-31"]), Within(&["ZA-12-30"]), 25.5, 71.0;
};

pub fn network(variants: &Variants) -> Network {
    let mut parts = PARTS.to_vec();
    if !variants.pole_shared {
        parts.retain(|p| !p.key.starts_with("mca"));
    }
    for (side, on) in [variants.cilioretinal.0, variants.cilioretinal.1].into_iter().enumerate() {
        if on {
            parts.extend([CILIORETINAL[side], CILIORETINAL[side + 2]]);
        }
    }
    parts.push(CROSSING);
    parts.extend(PUPIL);
    // Order of the flow: arteries, retina, fibres, brain. The chiasm comes before the tracts.
    let rank = |p: &Part| {
        let stem = p.key.strip_suffix("-r").or(p.key.strip_suffix("-l")).unwrap_or(p.key);
        match (p.kind, stem) {
            (Vessel, "cilio") => 1,
            (Vessel, _) => 0,
            (Retina, _) => 2,
            (_, "crossing" | "side") => 4,
            _ if p.layer == P => 6,
            (_, "tract" | "lgn" | "rad-u" | "rad-l" | "v1-u" | "v1-l" | "v1-front" | "v1-tip") => 5,
            _ => 3,
        }
    };
    parts.sort_by_key(rank);

    let mut links = Vec::new();
    let keys: Vec<&'static str> = parts.iter().map(|p| p.key).collect();
    let find = |stem: &str, side: &str| {
        let want = format!("{stem}-{side}");
        keys.iter().copied().find(|k| *k == want)
    };
    let mut chiasm = Vec::new();
    let mut join = |from: (&str, &str), to: (&str, &str), carries, share, way| {
        if let (Some(a), Some(b)) = (find(from.0, from.1), find(to.0, to.1)) {
            links.push(Link { way, ..Link::new(a, b, carries, share) });
        }
    };
    for side in ["r", "l"] {
        for (from, to, share) in [
            ("ica", "oa", 1.0), ("oa", "cra", 1.0), ("cra", "a-ut", 1.0), ("cra", "a-un", 1.0), ("cra", "a-lt", 1.0), ("cra", "a-ln", 1.0),
            ("oa", "pca-t", 1.0), ("oa", "pca-n", 1.0), ("pca-t", "cilio", 1.0), ("cilio", "inner-m", 1.0),
            // Both ciliary trunks reach the ring; either is enough in this model.
            ("pca-t", "ring-u", 1.0), ("pca-n", "ring-u", 1.0), ("pca-t", "ring-l", 1.0), ("pca-n", "ring-l", 1.0),
            ("ring-u", "disc-u", 1.0), ("ring-l", "disc-l", 1.0),
            ("a-ut", "inner-ut", 1.0), ("a-un", "inner-un", 1.0), ("a-lt", "inner-lt", 1.0), ("a-ln", "inner-ln", 1.0),
            ("pca-t", "outer-t", 1.0), ("pca-n", "outer-n", 1.0),
            ("pca", "v1-u", 1.0), ("pca", "v1-l", 1.0), ("pca", "v1-front", 1.0), ("pca", "v1-tip", 1.0),
        ] {
            join((from, side), (to, side), Carries::Blood, share, Way::Usual);
        }
        join(("eca", side), ("oa", side), Carries::Blood, 0.8, Way::BypassBefore);
        if variants.pole_shared {
            join(("mca", side), ("v1-tip", side), Carries::Blood, 1.0, Way::Usual);
        }
        for (from, to) in [
            ("outer-t", "inner-ut"), ("outer-t", "inner-lt"), ("outer-n", "inner-un"), ("outer-n", "inner-ln"), ("outer-t", "inner-m"),
            ("inner-ut", "fib-u"), ("inner-ut", "fib-m"), ("inner-lt", "fib-l"), ("inner-lt", "fib-m"), ("inner-m", "fib-m"),
            ("inner-un", "fib-n"), ("inner-ln", "fib-n"),
            ("fib-u", "disc-u"), ("fib-l", "disc-l"), ("fib-m", "disc-u"), ("fib-m", "disc-l"), ("fib-n", "disc-u"), ("fib-n", "disc-l"),
            ("disc-u", "nerve"), ("disc-l", "nerve"), ("nerve", "junction"), ("junction", "side"), ("side", "tract"),
            ("tract", "lgn"), ("lgn", "rad-u"), ("lgn", "rad-l"), ("rad-u", "v1-u"), ("rad-l", "v1-l"),
            ("rad-u", "v1-tip"), ("rad-l", "v1-tip"), ("rad-u", "v1-front"), ("rad-l", "v1-front"),
            ("tract", "pretectal"), ("pretectal", "pupil-nucleus"), ("pupil-nucleus", "third"), ("third", "iris"),
        ] {
            join((from, side), (to, side), Carries::Signal, 1.0, Way::Usual);
        }
        let other = if side == "r" { "l" } else { "r" };
        join(("pretectal", side), ("pupil-nucleus", other), Carries::Signal, 1.0, Way::Usual);
        let (junction, tract) = (find("junction", side), find("tract", side));
        if let (Some(j), Some(t)) = (junction, tract) {
            chiasm.push(Link::new(j, "crossing", Carries::Signal, 1.0));
            chiasm.push(Link::new("crossing", t, Carries::Signal, 1.0));
        }
    }
    links.extend(chiasm);
    Network { parts, links }
}
