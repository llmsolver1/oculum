use super::*;

#[test]
fn phase_controls_stay_fixed_and_captions_fit() {
    for width in [232., 290., 362.] {
        let mut state = AppState::new();
        state.body.load_system(1);
        movement(&mut state.body, 0);
        let mut rt = rune::Runtime::new(
            state,
            |s, _| controller(&s.body),
            (width, 2400.),
            rune::Env::new(true, 1.),
        );
        rt.frame(0.);
        for (i, &(_, title, _, _)) in MOTIONS.iter().enumerate() {
            rt.update(move |s, tx| {
                movement(&mut s.body, i);
                tx.instant();
            });
            rt.frame(0.);
            let bounds = |rt: &rune::Runtime<AppState>, key: &str| {
                rt.elements()
                    .into_iter()
                    .find(|e| e.key.as_deref() == Some(key))
                    .unwrap()
                    .rect
            };
            let controls = |rt: &rune::Runtime<AppState>| {
                ["phase-prev", "phase-next", "motion-play", "joint-motion"].map(|k| bounds(rt, k))
            };
            let expected = controls(&rt);
            for &(_, phase, _) in movement::phases(i) {
                rt.click_by_role("button", phase);
                rt.settle_all();
                rt.frame(0.);
                assert_eq!(controls(&rt), expected, "{title} / {phase} at {width}");
                let caption = bounds(&rt, "phase-caption");
                assert!(
                    caption[3] <= if i < 6 { 74. } else { 94. },
                    "{title} / {phase} at {width}: {caption:?}"
                );
            }
        }
    }
}

#[test]
fn movement_tint_tracks_phases_on_packed_part_ids() {
    let mut b = Body::new();
    b.load_system(1);
    for (i, &(_, title, _, _)) in MOTIONS.iter().enumerate() {
        movement(&mut b, i);
        let visible = b.visible();
        let ids: Vec<u8> = visible
            .iter()
            .flat_map(|&id| ((id + 1) as u32).to_le_bytes())
            .collect();
        let mut previous = None;
        for &(time, phase, _) in movement::phases(i) {
            b.muscle.progress = time;
            let mut pixels = vec![100; ids.len()];
            highlight(&b, &mut pixels, &ids);
            let lit: Vec<_> = visible
                .iter()
                .zip(pixels.chunks_exact(4))
                .filter(|(_, px)| px[0] > px[1] && px[1] > px[2])
                .map(|(&id, _)| &catalog().parts[id])
                .collect();
            assert_eq!(lit.is_empty(), phase == "Flight", "{title} / {phase}");
            assert!(
                lit.iter()
                    .all(|p| p.layer == 1 && !matches(&p.name, "bursa|sheath|tendon of"))
            );
            let active = |term: &str| lit.iter().any(|p| p.name.contains(term));
            match i {
                3 => {
                    assert!(active("gluteus maximus") && active("vastus"));
                    assert_eq!(active("soleus"), phase == "Bottom position");
                    assert!(!active("semitendinosus"));
                }
                4 | 5 => {
                    assert_eq!(
                        active("serratus anterior"),
                        matches!(phase, "Hand support" | "Bar support" | "End of the press")
                    );
                    assert_eq!(active("triceps brachii"), phase != "Bottom position");
                    assert_eq!(active("pectoralis major"), !active("serratus anterior"));
                }
                6.. => {
                    for term in MOTIONS[i].3.split('|') {
                        assert!(active(term), "{title}: missing {term}");
                    }
                }
                _ => {}
            }
            if i < 6 {
                assert_ne!(previous.as_ref(), Some(&pixels), "{title} / {phase}");
            }
            if (2..=5).contains(&i) && !lit.is_empty() {
                for side in ["Left ", "Right "] {
                    assert!(
                        lit.iter().any(|p| p.name.starts_with(side)),
                        "{title} / {phase}: {side}"
                    );
                }
            }
            previous = Some(pixels);
        }
    }
}

#[test]
fn rendered_muscle_disclosures_and_motion_buttons() {
    let mut rt = rune::Runtime::new(
        AppState::new(),
        |s, _| col().w(242.).child(system_tree(&s.body)),
        (242., 2400.),
        rune::Env::new(true, 1.),
    );
    rt.frame(0.);
    rt.click_by_role("button", "Muscles");
    rt.click_by_role_in("tree-level-2", "button", "Movements");
    for (i, name) in GROUPS.iter().enumerate() {
        rt.click_by_role_in("tree-level-3", "button", name);
        assert_eq!(MOTIONS[rt.state.body.muscle.motion.unwrap()].0, i);
    }
    rt.click_by_role_in("tree-level-2", "button", "Attachments");
    assert_eq!(rt.state.body.muscle.scene, Some("Attachments"));
    for (g, (title, scenes)) in REGIONAL.iter().enumerate() {
        rt.click_by_role_in("tree-level-2", "button", title);
        for (i, (name, _)) in scenes.iter().enumerate() {
            let depth = if let Some((first, group)) = disclosure(g, i) {
                if first == i {
                    rt.click_by_role_in("tree-level-3", "button", group);
                }
                4
            } else {
                3
            };
            rt.click_by_role_in(&format!("tree-level-{depth}"), "button", name);
            assert_eq!(rt.state.body.muscle.preset, Some((g, i)));
            for (v, option) in views(name).iter().enumerate() {
                rt.click_by_role_in(&format!("tree-level-{}", depth + 1), "button", option);
                assert_eq!(rt.state.body.muscle.view, v);
            }
        }
    }
}

#[test]
fn regional_views_resolve_against_the_packed_catalog() {
    let mut b = Body::new();
    b.load_system(1);
    for (g, (_, entries)) in REGIONAL.iter().enumerate() {
        for (i, (name, _)) in entries.iter().enumerate() {
            for v in 0..views(name).len().max(1) {
                regional(&mut b, g, i, v);
                assert_eq!(b.muscle.preset, Some((g, i)), "{name}");
                assert_eq!(b.muscle.view, v, "{name}");
                let parts: Vec<_> = b.visible().iter().map(|&id| &catalog().parts[id]).collect();
                assert!(parts.iter().any(|p| p.layer == 1), "{name}");
                if i != 0 && (g >= 3 || *name == "Eye") {
                    assert!(!parts.iter().any(|p| p.name.starts_with("Left ")), "{name}");
                }
                if *name == "Eye" {
                    assert_eq!(parts.iter().filter(|p| p.layer == 1).count(), 11);
                    assert!(parts.iter().any(|p| p.name == "Right optic nerve (II)"));
                    assert!(!b.orbit);
                }
                if *name == "Plantar aponeurosis" {
                    assert_eq!(
                        catalog().parts[b.selected.unwrap()].name,
                        "Right plantar aponeurosis"
                    );
                }
            }
        }
    }
}

#[test]
fn movements_resolve_their_prime_movers_without_accessory_sheaths() {
    let mut b = Body::new();
    b.load_system(1);
    for (i, (_, name, _, terms)) in MOTIONS.iter().enumerate() {
        movement(&mut b, i);
        let visible = b.visible();
        for term in terms.split('|') {
            assert!(
                visible.iter().any(|&id| {
                    let p = &catalog().parts[id];
                    p.layer == 1
                        && p.name.contains(term)
                        && p.name.starts_with("Right ")
                        && !matches(&p.name, "bursa|sheath|tendon of")
                }),
                "{name}: {term}"
            );
        }
    }
}
