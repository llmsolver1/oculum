//! Laws of the model, for every part and state, not single cases.

use oculum_pathways::layout::{HEIGHT, View, Window, map};
use oculum_pathways::why::{MORE_SOURCES, RULES, SOURCES, source_by_key};
use oculum_pathways::*;

fn organs() -> [State; 2] {
    [State::healthy(Organ::Heart), State::healthy(Organ::Eye)]
}

fn every_variant() -> Vec<State> {
    let mut all = Vec::new();
    for dominance in [Dominance::Right, Dominance::Left, Dominance::Balanced] {
        for collaterals in [false, true] {
            all.push(State { variants: Variants { dominance, collaterals, ..Variants::default() }, ..State::healthy(Organ::Heart) });
        }
    }
    for (a, b, pole_shared) in [(false, false, true), (true, true, true), (true, false, false)] {
        all.push(State { variants: Variants { cilioretinal: (a, b), pole_shared, ..Variants::default() }, ..State::healthy(Organ::Eye) });
    }
    all
}

fn left(state: &State) -> Vec<f64> {
    match effect(state) {
        Effect::Heart(e) => e.left,
        Effect::Eye(e) => e.left,
    }
}

#[test]
fn network_is_sound_in_every_variant() {
    for s in every_variant() {
        let n = s.network();
        for (i, p) in n.parts.iter().enumerate() {
            assert_eq!(n.index(p.key), Some(i), "{} twice", p.key);
            assert!(p.key.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-'), "{}", p.key);
            assert!(!p.name.is_empty() && !p.short.is_empty());
            assert!((0.0..=100.0).contains(&p.at.0) && (0.0..=HEIGHT).contains(&p.at.1), "{} off the map", p.key);
            assert!(n.links.iter().any(|l| l.from == p.key || l.to == p.key), "{} is not linked", p.key);
        }
        for l in &n.links {
            let (from, to) = (n.index(l.from), n.index(l.to));
            assert!(from.is_some() && to.is_some(), "{} -> {}", l.from, l.to);
            if l.way == Way::Usual {
                assert!(from < to, "{} -> {} runs backwards", l.from, l.to);
            }
        }
    }
}

/// Mesh keys exist in the table of the atlas and mean what the part says.
#[test]
fn meshes_exist_in_the_atlas() {
    let table = include_str!("../../oculum-import/data/parts.tsv");
    let name = |key: &str| table.lines().find_map(|l| l.strip_prefix(key)?.strip_prefix('\t')).map(|r| r.split('\t').next().unwrap_or(""));
    for s in every_variant() {
        for p in s.network().parts {
            let (Mesh::Own(keys) | Mesh::Within(keys)) = p.mesh else { continue };
            assert!(!keys.is_empty());
            for k in keys {
                let found = name(k).unwrap_or_else(|| panic!("{}: no mesh {k}", p.key));
                if s.organ == Organ::Eye {
                    let other = if p.key.ends_with("-r") { "Left " } else if p.key.ends_with("-l") { "Right " } else { continue };
                    assert!(!found.starts_with(other), "{}: {found} is on the other side", p.key);
                }
            }
        }
    }
}

#[test]
fn nothing_blocked_everything_works() {
    for s in every_variant() {
        assert!(left(&s).iter().all(|&l| l == 1.0), "{}", s.to_text());
    }
}

/// A block harms only what lies behind it. The conduction system may also fall silent above it never.
#[test]
fn nothing_before_a_block_fails() {
    for s in every_variant() {
        let n = s.network();
        for p in &n.parts {
            if !Fault::Blocked.fits(p, s.organ) {
                continue;
            }
            let behind = n.behind(p.key);
            for (q, l) in n.parts.iter().zip(left(&s.clone().with(p.key, Fault::Blocked))) {
                assert!(l == 1.0 || behind.contains(&q.key), "{}: block in {} harms {}", s.to_text(), p.key, q.key);
            }
        }
    }
}

/// More narrowing never brings more blood, and effort never less need.
#[test]
fn supply_falls_with_narrowing() {
    for key in ["lm", "lad-prox", "lcx-prox", "rca-prox", "pda"] {
        for effort in [false, true] {
            let mut last = 0.0;
            for p in [10, 40, 60, 80, 90, 95, 99] {
                let mut s = State::healthy(Organ::Heart).with(key, Fault::Narrowed(p));
                s.effort = effort;
                let short = heart::effect(&s).muscle_short;
                assert!(short >= last - 1e-9, "{key} {p} %");
                last = short;
            }
            assert!(last > 0.0);
        }
        let rest = heart::effect(&State::healthy(Organ::Heart).with(key, Fault::Narrowed(70)));
        assert_eq!(rest.muscle_short, 0.0, "{key}: 70 % is enough at rest");
    }
}

#[test]
fn two_supplies_need_two_blocks() {
    let lost = |text: &str, key: &str| {
        let s = State::parse(text).unwrap();
        left(&s)[s.network().index(key).unwrap()] < 0.5
    };
    let two = [
        ("heart.collaterals", "rca-prox_x", "lad-prox_x", "seg-4"),
        ("heart.collaterals", "lad-mid_x", "rca-dist_x", "seg-17"),
        ("eye", "pca-l_x", "mca-l_x", "v1-tip-l"),
        ("eye", "ica-r_x", "eca-r_x", "oa-r"),
        ("eye", "pca-t-r_x", "pca-n-r_x", "disc-u-r"),
    ];
    for (base, a, b, part) in two {
        assert!(!lost(&format!("{base}.{a}"), part), "{part} lives with {a}");
        assert!(!lost(&format!("{base}.{b}"), part), "{part} lives with {b}");
        assert!(lost(&format!("{base}.{a}.{b}"), part), "{part} dies with both");
    }
    // Without the second supply one block is enough.
    assert!(lost("heart.rca-prox_x", "seg-4"));
    assert!(lost("eye.pole-single.pca-l_x", "v1-tip-l"));
    // Bundle of His: two arteries.
    let s = |t: &str| heart::effect(&State::parse(t).unwrap()).at_risk;
    assert!(!s("heart.s1_x").contains(&"his") && !s("heart.rca-prox_x").contains(&"his"));
    assert!(s("heart.rca-prox_x.s1_x").contains(&"his"));
}

/// Swapping left and right mirrors both fields and both pupils.
#[test]
fn eye_is_symmetric() {
    let n = State::healthy(Organ::Eye).network();
    for p in n.parts.iter().filter(|p| p.key.ends_with("-l")) {
        let twin = format!("{}-r", p.key.strip_suffix("-l").unwrap());
        let (a, b) = [p.key, &twin].map(|k| eye::effect(&State::healthy(Organ::Eye).with(k, Fault::Blocked))).into();
        for x in (-90..=90).step_by(6) {
            for y in (-60..=54).step_by(6) {
                // The fixation point itself has no direction: it is the tip of every wedge.
                if (x, y) == (0, 0) {
                    continue;
                }
                for (own, other) in [(0, 1), (1, 0)] {
                    let see = |e: &eye::Effect, i: usize, x: i32| oculum_vision::evaluate_field(&e.fields[i], f64::from(x), f64::from(y), 0.0).transmission;
                    assert!((see(&a, own, x) - see(&b, other, -x)).abs() < 1e-6, "{} at {x},{y}", p.key);
                }
            }
        }
        assert_eq!(a.pupils.weaker.map(|w| 1 - w.0), b.pupils.weaker.map(|w| w.0), "{}", p.key);
        assert_eq!(a.pupils.fixed[0], b.pupils.fixed[1]);
    }
}

/// The way of every piece of the field follows links of the network.
#[test]
fn signal_follows_the_links() {
    for s in every_variant().into_iter().filter(|s| s.organ == Organ::Eye) {
        let n = s.network();
        for c in eye::field::Cell::all() {
            for pair in c.way(&n).windows(2) {
                assert!(n.links.iter().any(|l| l.from == pair[0] && l.to == pair[1] && l.carries == Carries::Signal), "{c:?}: no link {} -> {}", pair[0], pair[1]);
            }
        }
    }
}

#[test]
fn text_is_stable_and_round_trips() {
    let mut states = every_variant();
    for s in every_variant() {
        for p in s.network().parts {
            for f in [Fault::Blocked, Fault::Narrowed(70), Fault::Weakened(50), Fault::Delayed(20), Fault::Dropping] {
                if f.fits(&p, s.organ) {
                    states.push(State { stage: Stage::Old, ..s.clone().with(p.key, f) });
                }
            }
        }
    }
    for s in states {
        let t = s.to_text();
        assert!(t.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"._-".contains(&b)), "{t}");
        assert_eq!(State::parse(&t), Some(s), "{t}");
    }
    // Written down so that old addresses keep their meaning.
    let s = State::parse("heart.pda_n90.old.left-dominant.lad-mid_x").unwrap();
    assert_eq!(s.to_text(), "heart.old.left-dominant.lad-mid_x.pda_n90");
    for wrong in ["", "liver", "heart.foo", "heart.lad-mid", "heart.lad-mid_q", "heart.lad-mid_n100", "heart.lad-mid_n", "heart.seg-1_x", "heart.lad-mid_x.lad-mid_n50", "eye.a-ut-r_n50", "heart.lad-mid_x1"] {
        assert_eq!(State::parse(wrong), None, "{wrong}");
    }
}

/// No label lies on another label, on a point, or outside: every map, every variant, two sizes.
#[test]
fn labels_never_overlap() {
    for s in every_variant() {
        let n = s.network();
        let layers: &[Layer] = if s.organ == Organ::Heart { &[Layer::Supply, Layer::Current, Layer::Blood] } else { &[Layer::Supply, Layer::Signal, Layer::Pupil] };
        for &layer in layers {
            let mut windows = vec![Window::DESKTOP, Window::PHONE];
            // On a phone the full maps of the eye show one side at a time.
            if s.organ == Organ::Eye && layer != Layer::Pupil {
                windows = vec![Window::DESKTOP, Window::PHONE.half(View::LeftHalf), Window::PHONE.half(View::RightHalf)];
            }
            for w in windows {
                let m = map(&n, layer, w);
                assert!(!m.placed.is_empty());
                for (i, a) in m.placed.iter().enumerate() {
                    let l = a.label;
                    let place = format!("{layer:?} {}x{} {}", w.width, w.height, a.key);
                    assert!(l.x >= 0.0 && l.y >= 0.0 && l.x + l.w <= w.width && l.y + l.h <= w.height, "{place} outside");
                    for b in &m.placed[i + 1..] {
                        assert!(!l.overlaps(&b.label), "{place} on the label of {}", b.key);
                        assert!(!a.point().overlaps(&b.point()), "{place}: points meet {}", b.key);
                    }
                    for b in m.placed.iter().filter(|b| b.key != a.key) {
                        assert!(!l.overlaps(&b.point()), "{place} on the point of {}", b.key);
                    }
                }
            }
        }
    }
}

#[test]
fn every_rule_has_a_source_and_plain_words() {
    let all: Vec<_> = SOURCES.iter().chain(&MORE_SOURCES).collect();
    for (i, s) in all.iter().enumerate() {
        assert!(s.pmid > 1000 && s.title.len() > 10 && (1950..=2026).contains(&s.year));
        assert!(!all[..i].iter().any(|o| o.key == s.key || o.pmid == s.pmid), "{} twice", s.key);
    }
    for (i, r) in RULES.iter().enumerate() {
        assert!(!r.sources.is_empty(), "{}", r.key);
        assert!(r.sources.iter().all(|k| source_by_key(k).is_some()), "{}", r.key);
        assert!(!RULES[..i].iter().any(|o| o.key == r.key), "{} twice", r.key);
        assert!(r.text.len() < 260 && r.text.ends_with('.'));
        for word in ["patient", "treat", "diagnos", "you should", "emergency"] {
            assert!(!r.text.to_lowercase().contains(word), "{}: {word}", r.key);
        }
    }
}

/// Every single fault explains itself.
#[test]
fn every_fault_has_a_reason() {
    for s in organs() {
        for p in s.network().parts.iter().filter(|p| Fault::Blocked.fits(p, s.organ)) {
            // Donors of a second supply, and vessels of the circulation outside the coronaries, change nothing alone.
            if p.key.starts_with("eca") || p.key.starts_with("mca") || p.layer == Layer::Blood {
                continue;
            }
            let why = match effect(&s.clone().with(p.key, Fault::Blocked)) {
                Effect::Heart(e) => e.why,
                Effect::Eye(e) => e.why,
            };
            assert!(!why.is_empty(), "{} has no reason", p.key);
        }
    }
}
