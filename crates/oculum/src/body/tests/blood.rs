//! Vessels are coloured by their blood: red for rich in oxygen, blue for poor.
use super::*;

const LUNG_ARTERIES: [&str; 25] = [
    "Pulmonary trunk", "Bifurcation of pulmonary trunk", "Left pulmonary artery", "Right pulmonary artery",
    "Superior lobar artery of right lung", "Middle lobar artery of right lung", "Inferior lobar artery of right lung",
    "Apical segmental artery of left lung", "Apical segmental artery of right lung",
    "Anterior segmental artery of left lung", "Anterior segmental artery of right lung",
    "Posterior segmental artery of left lung", "Posterior segmental artery of right lung",
    "Superior segmental artery of left lung", "Superior segmental artery of right lung",
    "Superior lingular artery of left lung", "Inferior lingular artery of left lung",
    "Lateral segmental artery of right lung", "Medial segmental artery of right lung",
    "Anterior basal segmental artery of left lung", "Anterior basal segmental artery of right lung",
    "Lateral basal segmental artery of left lung", "Lateral basal segmental artery of right lung",
    "Medial basal segmental artery of left lung", "Posterior basal segmental artery of left lung",
];
const MORE_LUNG_ARTERIES: [&str; 2] =
    ["Medial basal segmental artery of right lung", "Posterior basal segmental artery of right lung"];
const LUNG_VEINS: [&str; 20] = [
    "Left superior pulmonary vein", "Left inferior pulmonary vein", "Right superior pulmonary vein",
    "Right inferior pulmonary vein", "Apicoposterior vein of left lung", "Anterior vein of left lung",
    "Lingular vein of left lung", "Superior lingular vein of left lung", "Inferior lingular vein of left lung",
    "Superior vein of left lung", "Superior basal vein of left lung", "Inferior basal vein of left lung",
    "Apical vein of right lung", "Posterior vein of right lung", "Anterior vein of right lung",
    "Lateral vein of right lung", "Medial vein of right lung", "Superior vein of right lung",
    "Superior basal vein of right lung", "Inferior basal vein of right lung",
];
/// The circulation of the body and the lung's own supply.
const RED: [&str; 5] = ["Ascending aorta", "Aortic arch", "Left coronary artery", "Bronchial artery", "Bronchial branch of arch of aorta"];
const BLUE: [&str; 4] = ["Superior vena cava", "Hepatic portal vein", "Coronary sinus", "Azygos vein"];

fn all(name: &str) -> Vec<&'static Part> {
    let found: Vec<_> = catalog().parts.iter().filter(|p| matches!(p.layer, 3 | 4) && p.name == name).collect();
    assert!(!found.is_empty(), "no vessel is called {name}");
    found
}

#[test]
fn vessels_have_the_colour_of_their_blood() {
    let (red, blue) = (LAYERS[3].2, LAYERS[4].2);
    assert_eq!((red, blue), (0xe54940, 0x659ee0));
    for (names, colour) in [
        (&LUNG_ARTERIES[..], blue), (&MORE_LUNG_ARTERIES, blue), (&LUNG_VEINS, red), (&RED, red), (&BLUE, blue),
    ] {
        for p in names.iter().flat_map(|n| all(n)) {
            assert_eq!(part_color(p, false), colour, "{} {}", p.id, p.name);
        }
    }
}

/// No vessel that is named after the lung is missing, in either data set. The bronchial arteries
/// come from the aorta, and segmental arteries lower down are those of kidney and liver.
#[test]
fn every_vessel_of_the_lung_is_known() {
    for p in catalog().parts.iter().filter(|p| matches!(p.layer, 3 | 4)) {
        let name = p.name.to_lowercase();
        let lung = ["pulmonary", " lung", "lingular", "lobar"].iter().any(|w| name.contains(w))
            || name.contains("segmental") && p.bounds[0][1] > 1.17 && !name.contains("hepatic") && !name.contains("portal");
        assert_eq!(p.blood() != p.layer, lung, "{} {}", p.id, p.name);
    }
}

#[test]
fn close_up_tissue_and_block_model_agree() {
    let material = |id: &str| material::assignments()[part_index(id).unwrap() + 1];
    assert_eq!(material("ZA-3-335"), material("ZA-3-59"));
    assert_ne!(material("ZA-3-335"), material("ZA-3-52"), "pulmonary trunk and aorta");
    assert_ne!(material("ZA-4-120"), material("ZA-4-220"), "pulmonary vein and vena cava");
    assert_ne!(material("ZA-3-213"), material("ZA-3-215"), "pulmonary and subclavian artery");
    assert_ne!(material("ZA-4-12"), material("ZA-4-18"), "vein of the lung and azygos vein");
}

/// In the system the great vessels at the heart look like their branches.
#[test]
fn the_great_vessels_match_their_branches_in_the_system() {
    let mut s = AppState::new();
    atlas_home(&mut s);
    atlas_open_system(&mut s, atlas_system_index("cardiovascular").unwrap());
    let choice = choice::of(&s.body);
    for (name, layer) in [
        ("Pulmonary trunk", 4), ("Bifurcation of pulmonary trunk", 4), ("Left pulmonary artery", 4), ("Right pulmonary artery", 4),
        ("Superior vena cava", 4), ("Ascending aorta", 3), ("Aortic arch", 3), ("Left superior pulmonary vein", 3),
        ("Left inferior pulmonary vein", 3), ("Right superior pulmonary vein", 3), ("Right inferior pulmonary vein", 3),
    ] {
        let i = catalog().parts.iter().position(|p| p.primary() && p.name == name).unwrap();
        assert_eq!(choice.colors[i + 1] & 0xff_ffff, LAYERS[layer].2, "{name}");
    }
}
