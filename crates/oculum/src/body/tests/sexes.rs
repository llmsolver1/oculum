//! No structure of the other sex is shown, listed or found.
use super::*;
use crate::state::AppState;

/// Words that only occur in names of the male (first) and the female body.
const WORDS: [&[&str]; 2] = [
    &[
        "penis", "testis", "testes", "testicular", "scrot", "prostat", "seminal gland", "seminal vesicle", "deferen",
        "epididym", "ejaculat", "spermatic", "cremaster",
    ],
    &[
        "uterus", "uterine", "ovary", "ovaries", "ovarian", "vagina", "cervix", "clitor", "labium maj", "labium min",
        "labia maj", "labia min", "vestibule of vagina", "mammary", "lactiferous", "female",
    ],
];

fn foreign(variant: u8, name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    WORDS[usize::from(1 - variant)].iter().any(|w| name.contains(w))
}
fn body(variant: u8) -> AppState {
    let mut s = AppState::new();
    atlas_home(&mut s);
    atlas_set_variant(&mut s, variant);
    s
}
/// Everything on the stage belongs to this body.
fn shown(s: &AppState, variant: u8, at: &str) -> Vec<usize> {
    assert_eq!(s.body.variant, variant, "{at}");
    let ids = s.body.visible();
    for &i in &ids {
        let p = &catalog().parts[i];
        assert!(p.fits(variant) && !foreign(variant, &p.name), "{at}: {} {}", p.id, p.name);
    }
    ids
}

#[test]
fn every_name_of_one_sex_is_marked() {
    for p in &catalog().parts {
        for v in [0, 1] {
            assert!(!(foreign(v, &p.name) && p.fits(v)), "{} {}", p.id, p.name);
        }
    }
}

#[test]
fn both_bodies_have_one_skin_one_bladder_and_their_own_urethra() {
    let mut lengths = [0.; 2];
    for v in [0, 1] {
        let mut s = body(v);
        let named = |ids: &[usize], term: &str| -> Vec<usize> {
            let has = |i: &&usize| catalog().parts[**i].name.to_lowercase().contains(term);
            ids.iter().filter(has).copied().collect()
        };
        let ids = shown(&s, v, "whole body");
        let skins: Vec<_> = ids.iter().filter(|&&i| catalog().parts[i].name == "Skin").collect();
        assert_eq!(skins.len(), 1);
        for (term, n) in [("urinary bladder", 1), ("urethra", 1), ("kidney", 2), ("ureter", 2 + 2 * usize::from(v))] {
            assert_eq!(named(&ids, term).iter().filter(|&&i| matches!(catalog().parts[i].layer, 9 | 18)).count(), n, "{v} {term}");
        }
        atlas_open_system(&mut s, atlas_system_index("urinary").unwrap());
        let ids = shown(&s, v, "urinary");
        let b = catalog().parts[named(&ids, "urethra")[0]].bounds;
        lengths[usize::from(v)] = b[1][1] - b[0][1];
        let bladder = catalog().parts[named(&ids, "urinary bladder")[0]].bounds;
        assert!(b[1][1] > bladder[0][1] - 0.001, "the urethra starts at the bladder");
        for side in ["left ureter", "right ureter"] {
            // Two pieces in the female body, without a gap.
            let mut runs: Vec<_> = named(&ids, side).iter().map(|&i| catalog().parts[i].bounds).collect();
            runs.sort_by(|a, b| a[0][1].total_cmp(&b[0][1]));
            assert!(runs.windows(2).all(|w| w[1][0][1] <= w[0][1][1]), "{side} {runs:?}");
        }
    }
    assert!((0.035..0.045).contains(&lengths[1]), "the female urethra is about 4 cm: {lengths:?}");
}

#[test]
fn systems_lists_and_structures_keep_to_one_body() {
    for v in [0, 1] {
        for (k, system) in ATLAS_SYSTEMS.iter().enumerate() {
            let mut s = body(v);
            atlas_open_system(&mut s, k);
            shown(&s, v, system.key);
            for (title, ids) in atlas::system_entries(v, k) {
                assert!(!foreign(v, title), "{} lists {title}", system.key);
                assert!(!ids.is_empty() && ids.iter().all(|&i| catalog().parts[i].fits(v)), "{title}");
                atlas_open_group(&mut s, ids.clone(), title.clone(), None);
                shown(&s, v, title);
                atlas_open_system(&mut s, k);
            }
        }
    }
}

#[test]
fn search_finds_only_this_body() {
    for v in [0, 1] {
        let s = body(v);
        let words = WORDS.iter().flat_map(|w| w.iter().copied());
        for q in words.chain(["urethra", "ureter", "bladder", "skin", "hair", "round ligament", "artery of", "dermatome s3"]) {
            for hit in crate::shell::search::search(&s, q) {
                if let crate::shell::search::Hit::BodyPart(i) = hit.hit {
                    let p = &catalog().parts[i];
                    assert!(p.fits(v) && !foreign(v, &hit.title), "{q}: {} {}", p.id, hit.title);
                }
            }
        }
        // Its own organs are found.
        let own = [["prostate", "testis", "urethra"], ["uterus", "ovary", "urethra"]][usize::from(v)];
        for q in own {
            assert!(!search_catalog(q, 14, v).is_empty(), "{q}");
        }
    }
}

#[test]
fn switching_the_body_never_leaves_the_other_ones_organ() {
    for v in [0, 1] {
        for (i, p) in catalog().parts.iter().enumerate().filter(|(_, p)| p.fits(v) && !p.fits(1 - v)) {
            let mut s = body(v);
            shell_open_part(&mut s, i);
            assert!(shown(&s, v, &p.name).contains(&i) || !p.specimen(), "{}", p.name);
            atlas_set_variant(&mut s, 1 - v);
            shown(&s, 1 - v, &p.name);
        }
    }
}

/// Pick numbers change between builds: what is kept for the next visit must name parts by key.
#[test]
fn a_saved_view_names_parts_by_key() {
    for (v, name) in [(0, "Prostate"), (1, "Female urethra")] {
        let mut s = body(v);
        let i = catalog().parts.iter().position(|p| p.name == name && p.primary()).unwrap();
        shell_open_part(&mut s, i);
        let kept = serde_json::to_string(&atlas_moment(&s.body)).unwrap();
        let m: serde_json::Value = serde_json::from_str(&kept).unwrap();
        assert!(m["group"].as_array().unwrap().iter().any(|g| g == catalog().parts[i].id.as_str()), "{kept}");
        assert_eq!(m["selected"], catalog().parts[i].id.as_str());
        let mut s = body(1 - v);
        atlas_restore(&mut s, &serde_json::from_str(&kept).unwrap());
        assert_eq!(s.body.selected, Some(i));
        shown(&s, v, name);
    }
}

#[test]
fn an_older_saved_view_of_the_female_body_stays_female() {
    for (old, now) in [("FJ3149", "ZA-X-18-72"), ("FJ3148", "ZA-X-18-18"), ("FJ2810", "ZA-X-21-0"), ("FJ3144", "ZA-X-18-70")] {
        let kept = serde_json::json!({"variant": 1, "group": [old], "selected": old});
        let mut s = body(0);
        atlas_restore(&mut s, &serde_json::from_value(kept).unwrap());
        shown(&s, 1, old);
        assert_eq!(s.body.selected, part_index(now), "{old}");
    }
}
