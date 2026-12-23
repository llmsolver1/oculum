//! Organ-system directory of the classic layout. The menus are content (the `atlas` pack's
//! `atlas_classic_systems[..].menu`). Each scene resolves names against a specific mesh pack:
//! e.g. cardiac and cerebral ventricles must never enter one another's scenes.
use super::content::{MenuItemDef, MeshPack, RuleDef, SceneDef};
use super::*;
use oculum_content::tr;

// Part::pack() numbers the framing branches on.
const DERMATOMES: usize = MeshPack::Dermatomes.index();
const TERRITORIES: usize = MeshPack::Territories.index();
const FEMALE: usize = MeshPack::Female.index();

/// The menu of classic system `system` (empty for the skeleton and muscles, which have trees).
fn menu_of(system: usize) -> &'static [MenuItemDef] {
    super::content::tables()
        .classic_defs
        .get(system)
        .map_or(&[], |d| d.menu.as_slice())
}

/// The classic systems that have a menu, with it.
#[cfg(any(test, all(feature = "review", target_arch = "wasm32")))]
fn menus() -> impl Iterator<Item = (usize, &'static [MenuItemDef])> {
    (0..SYSTEMS.len())
        .map(|i| (i, menu_of(i)))
        .filter(|(_, m)| !m.is_empty())
}

// Only resolve on selection, never in the per-frame UI builder.
fn members(rules: &[RuleDef]) -> Vec<usize> {
    let rules: Vec<(usize, Vec<&super::content::Term>)> = rules
        .iter()
        .map(|r| (r.pack.index(), r.all_terms().collect()))
        .collect();
    let names = &search_index().parts;
    catalog()
        .parts
        .iter()
        .enumerate()
        .filter_map(|(i, p)| {
            if p.id.starts_with("MR-") {
                return None;
            }
            let pack = p.pack();
            let name = &names[i].0;
            rules
                .iter()
                .any(|(id, terms)| pack == *id && terms.iter().any(|term| term.matches(name)))
                .then_some(i)
        })
        .collect()
}

fn choose(b: &mut Body, scene: &'static SceneDef) {
    let ids = members(&scene.rules);
    if ids.is_empty() {
        return;
    }
    let branch = b.tree.branch;
    b.restore();
    b.tree.branch = branch;
    b.listing = false;
    b.resources = false;
    b.isolate(ids);
    b.tree.scene = Some(tr(&scene.scene));
    b.angles = scene.angles.unwrap_or([0.; 2]);
    // Keep long vessels and nerve trunks in the model, but frame the local landmark.
    let anchor = scene.anchor.as_deref().and_then(|anchor| {
        b.tree
            .original
            .iter()
            .copied()
            .find(|&i| catalog().parts[i].name == anchor)
    });
    if let Some(id) = anchor {
        b.focus(&[id]);
        b.half = b.half.max(scene.anchor_half.unwrap_or(0.065));
    }
    // Let Layers derive regions from the meshes. Bilateral limbs have a
    // midline pivot, and many nerves and vessels cross regional boundaries.
    let first = scene.rules.first().map(|r| r.pack.index());
    b.region = if first == Some(FEMALE) { 5 } else { 0 };
    if matches!(first, Some(DERMATOMES | TERRITORIES)) {
        // Frame the entire skin map at the atlas overview scale, centred
        // on its own bounds so switching between the two maps stays aligned.
        if let Some(whole) = REGIONS.first() {
            b.half = whole.2;
        }
    }
    slice::set(b, scene.slice.clamp(0, 3));
}

/// A scene's button text.
fn short_label(scene: &'static SceneDef) -> &'static str {
    tr(scene.short.as_ref().unwrap_or(&scene.scene))
}

/// A diagram page's title (empty if the diagram has no such page).
fn page_title(g: usize, i: usize) -> &'static str {
    micro::pages(g).get(i).copied().unwrap_or("")
}

fn count(items: &[MenuItemDef]) -> usize {
    items
        .iter()
        .map(|item| match item {
            MenuItemDef::Group { items, .. } => count(items),
            MenuItemDef::Note { .. } => 0,
            _ => 1,
        })
        .sum()
}
pub(super) fn menu(b: &Body) -> El {
    let mut list = col().w_full().gap(7.);
    let mut items = menu_of(b.system);
    let mut title = SYSTEMS[b.system].0;
    let mut level = 2;
    loop {
        let mut choices = row().w_full().flex_wrap().gap(5.);
        if level == 2 {
            choices = choices.child(tree::node(
                caption("classic.overview"),
                b.only.is_none(),
                false,
                |s| {
                    s.dissect = false;
                    s.body.plane = 0;
                    s.body.load_system(s.body.system);
                },
            ));
        }
        let mut next = None;
        let mut note = None;
        for (index, item) in items.iter().enumerate() {
            let (label, button) = match item {
                MenuItemDef::Note { note: text } => {
                    note = Some(tr(text));
                    continue;
                }
                MenuItemDef::Group {
                    group,
                    items: children,
                } => {
                    let name = tr(group);
                    let children = children.as_slice();
                    let open = if level == 2 {
                        b.subsection == index + 1
                    } else if level == 3 {
                        b.tree.branch == Some(name)
                    } else {
                        b.path.get(level - 4) == Some(&name)
                    };
                    if open {
                        next = Some((name, children));
                    }
                    (
                        name,
                        tree::group(name, count(children), open, level, move |s| {
                            if level == 2 {
                                s.body.subsection = if open { 0 } else { index + 1 };
                                s.body.tree.branch = None;
                                s.body.path.clear();
                            } else if level == 3 {
                                s.body.tree.branch = (!open).then_some(name);
                                s.body.path.clear();
                            } else {
                                s.body.path.truncate(level - 4);
                                if !open {
                                    s.body.path.push(name);
                                }
                            }
                        }),
                    )
                }
                MenuItemDef::Scene(scene) => {
                    let name = tr(&scene.scene);
                    (
                        name,
                        tree::node(short_label(scene), b.tree.scene == Some(name), true, move |s| {
                            s.dissect = false;
                            choose(&mut s.body, scene);
                        }),
                    )
                }
                &MenuItemDef::Illustration { illustration: [g, i] } => {
                    let name = page_title(g, i);
                    if name.is_empty() || g >= 7 {
                        continue;
                    }
                    (name, tree::node(name, false, true, move |s| micro::open(s, g, i)))
                }
                MenuItemDef::Eye { eye, camera } => {
                    let (name, camera) = (tr(eye), camera.preset());
                    (
                        name,
                        tree::node(name, false, true, move |s| {
                            open_eye(s);
                            s.set_camera(camera);
                        }),
                    )
                }
            };
            choices = choices.child(button.label(label));
        }
        let mut section = col().w_full().gap(7.).child(choices);
        if let Some(text) = note {
            section = section.child(para(text, 10.2, MUTED));
        }
        if level > 2 && next.is_none() {
            let selected = b.tree.scene.filter(|label| {
                items
                    .iter()
                    .any(|item| matches!(item, MenuItemDef::Scene(scene) if tr(&scene.scene) == *label))
            });
            section = section.child(
                txt(selected.unwrap_or(caption("classic.choose")), 10.2, 550., MUTED)
                    .w_full()
                    .wrap(),
            );
        }
        list = list.child(tree::level(level, title, section));
        let Some((name, children)) = next else {
            break;
        };
        title = name;
        items = children;
        level += 1;
    }
    list
}

#[cfg(all(feature = "review", target_arch = "wasm32"))]
pub(super) fn review(cases: &mut review::Cases) {
    fn walk(
        cases: &mut review::Cases,
        system: usize,
        items: &'static [MenuItemDef],
        path: &str,
        section: usize,
        branch: Option<&'static str>,
    ) {
        for (i, item) in items.iter().enumerate() {
            match item {
                MenuItemDef::Group {
                    group,
                    items: children,
                } => {
                    let name = tr(group);
                    let (section, branch) = if section == 0 {
                        (i + 1, None)
                    } else {
                        (section, Some(name))
                    };
                    walk(
                        cases,
                        system,
                        children,
                        &format!("{path} / {name}"),
                        section,
                        branch,
                    );
                }
                MenuItemDef::Scene(scene) => {
                    let name = tr(&scene.scene);
                    cases.add("systems", format!("{path} / {name}"), move |b| {
                        b.load_system(system);
                        b.subsection = section;
                        b.tree.branch = branch;
                        choose(b, scene);
                        b.tree.scene == Some(name)
                    })
                }
                MenuItemDef::Eye { .. } | MenuItemDef::Note { .. } | MenuItemDef::Illustration { .. } => {}
            }
        }
    }
    for (i, items) in menus() {
        walk(cases, i, items, SYSTEMS[i].0, 0, None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    const HEARING: usize = MeshPack::Hearing.index();

    #[test]
    fn navigate_all_buttons_through_the_rendered_tree() {
        fn render(s: &AppState, _: &mut Cx<AppState>) -> El {
            col().w(242.).child(system_tree(&s.body))
        }
        fn walk_buttons(
            rt: &mut rune::Runtime<AppState>,
            items: &'static [MenuItemDef],
            level: usize,
            counts: &mut [usize; 3],
        ) {
            let key = format!("tree-level-{level}");
            for item in items {
                let name = match item {
                    MenuItemDef::Note { .. } => continue,
                    MenuItemDef::Scene(scene) => tr(&scene.scene),
                    MenuItemDef::Group { group, .. } => tr(group),
                    MenuItemDef::Eye { eye, .. } => tr(eye),
                    &MenuItemDef::Illustration { illustration: [g, i] } => page_title(g, i),
                };
                rt.click_by_role_in(&key, "button", name);
                rt.settle_all();
                rt.frame(1. / 60.);
                match item {
                    MenuItemDef::Group { items: children, .. } => {
                        let child_key = format!("tree-level-{}", level + 1);
                        assert!(
                            rt.elements().iter().any(|e| e.key.as_deref() == Some(&child_key)),
                            "{key} / {name}"
                        );
                        walk_buttons(rt, children, level + 1, counts);
                        rt.click_by_role_in(&key, "button", name);
                        rt.settle_all();
                        rt.frame(1. / 60.);
                    }
                    MenuItemDef::Scene(_) => {
                        assert_eq!(rt.state.body.tree.scene, Some(name), "{key}");
                        assert!(!rt.state.body.visible().is_empty());
                        counts[0] += 1;
                    }
                    MenuItemDef::Illustration { .. } => {
                        assert!(rt.state.body.micro.active, "{name}");
                        rt.state.body.micro.active = false;
                        counts[1] += 1;
                    }
                    MenuItemDef::Eye { camera, .. } => {
                        assert!(!rt.state.body.active);
                        assert_eq!(rt.state.camera, camera.preset());
                        show_body(&mut rt.state);
                        counts[2] += 1;
                    }
                    MenuItemDef::Note { .. } => unreachable!(),
                }
            }
        }
        let mut rt = rune::Runtime::new(AppState::new(), render, (242., 2400.), rune::Env::new(true, 1.));
        rt.frame(1. / 60.);
        let mut counts = [0; 3];
        for (i, items) in menus() {
            rt.click_by_role("button", SYSTEMS[i].0);
            rt.settle_all();
            rt.frame(1. / 60.);
            assert_eq!(rt.state.body.system, i);
            rt.click_by_role_in("tree-level-2", "button", "Overview");
            walk_buttons(&mut rt, items, 2, &mut counts);
        }
        assert_eq!(counts, [192, 38, 4]);
    }

    fn walk(items: &'static [MenuItemDef], visit: &mut impl FnMut(&'static str, &'static SceneDef)) {
        for item in items {
            match item {
                MenuItemDef::Group { items, .. } => walk(items, visit),
                MenuItemDef::Scene(scene) => visit(tr(&scene.scene), scene),
                MenuItemDef::Eye { .. } | MenuItemDef::Note { .. } | MenuItemDef::Illustration { .. } => {}
            }
        }
    }

    /// The scene named `name` in classic system `system`'s menu.
    fn scene(system: usize, name: &str) -> &'static SceneDef {
        let mut found = None;
        walk(menu_of(system), &mut |label, scene| {
            if label == name {
                found = Some(scene);
            }
        });
        found.unwrap_or_else(|| panic!("no scene {name}"))
    }

    #[test]
    fn the_seven_menus_are_in_place() {
        let systems: Vec<usize> = menus().map(|(i, _)| i).collect();
        assert_eq!(systems, (2..=8).collect::<Vec<_>>());
    }

    #[test]
    fn catalogue_coverage() {
        let parts = &catalog().parts;
        let mut total = HashSet::new();
        // Every scene in both bodies: a rule may name parts that only one of them has.
        for (v, (index, items)) in [0, 1].into_iter().flat_map(|v| menus().map(move |m| (v, m))) {
            let mut labels = HashSet::new();
            let mut meshes = HashSet::new();
            let mut b = Body::new();
            b.load_system(index);
            walk(items, &mut |name, scene| {
                b.variant = v;
                assert!(labels.insert(name), "ambiguous scene: {name}");
                choose(&mut b, scene);
                assert_eq!(b.tree.scene, Some(name));
                assert_eq!(b.visible(), b.tree.original);
                assert!(b.half.is_finite() && b.half > 0.);
                if let Some(anchor) = &scene.anchor {
                    assert!(
                        b.tree.original.iter().any(|&i| parts[i].name == *anchor),
                        "{name}: missing camera anchor {anchor}"
                    );
                }
                for rule in &scene.rules {
                    let pack = rule.pack.index();
                    for term in rule.all_terms() {
                        let named = |p: &&Part| p.pack() == pack && term.matches(&p.name.to_ascii_lowercase());
                        assert!(parts.iter().any(|p| named(&p)), "{name}: nothing is called '{term:?}'");
                        if !parts.iter().filter(named).any(|p| p.fits(b.variant)) {
                            continue;
                        }
                        assert!(
                            b.tree.original.iter().any(|&i| named(&&parts[i])),
                            "{name}: missing '{term:?}' in pack {pack}"
                        );
                    }
                }
                for &id in &b.tree.original {
                    let p = &parts[id];
                    assert!(p.index_count > 0 && p.vertex_count > 0 && !p.id.starts_with("MR-"));
                    meshes.insert(id);
                    total.insert(id);
                }
            });
            println!(
                "{}: {} scenes, {} meshes",
                SYSTEMS[index].0,
                labels.len(),
                meshes.len()
            );
        }
        println!("{} distinct preset meshes", total.len());
    }

    #[test]
    fn every_rule_names_a_set_that_exists() {
        for (_, items) in menus() {
            walk(items, &mut |name, scene| {
                for rule in &scene.rules {
                    if let Some(set) = &rule.set {
                        assert!(
                            oculum_content::catalogue::<super::super::content::TermSetDef>()
                                .get(set)
                                .is_some(),
                            "{name}: no term set {set}"
                        );
                    }
                    assert!(rule.all_terms().next().is_some(), "{name}: a rule without terms");
                }
            });
        }
    }

    #[test]
    fn supplemental_scenes_keep_their_own_reference_and_framing() {
        let mut b = Body::new();
        b.load_system(4);
        for (name, pack, count) in [
            ("Dermatomes", DERMATOMES, 62),
            ("Sensory territories", TERRITORIES, 72),
        ] {
            choose(&mut b, scene(4, name));
            assert_eq!(b.tree.original.len(), count);
            assert!(
                b.tree
                    .original
                    .iter()
                    .all(|&id| catalog().parts[id].pack() == pack)
            );
            assert!(b.pivot[1] - b.half < 0. && b.pivot[1] + b.half > 1.71);
        }

        b.load_system(7);
        let female = menu_of(7)
            .iter()
            .find_map(|item| match item {
                MenuItemDef::Group { group, items } if tr(group) == "Female genital" => Some(items.as_slice()),
                _ => None,
            })
            .expect("Female genital menu");
        walk(female, &mut |name, scene| {
            choose(&mut b, scene);
            assert_eq!(b.mask(), 1 << 18, "{name}");
            assert_eq!(b.region, 5);
            assert!((0.79..0.95).contains(&b.pivot[1]) && b.half < 0.28, "{name}");
            let ids = &b.tree.original;
            assert!(ids.iter().all(|&i| catalog().parts[i].pack() == FEMALE));
            let has = |part: &str| ids.iter().any(|&i| catalog().parts[i].name == part);
            match name {
                "Uterus and adnexa" => {
                    assert!(has("Body of uterus") && has("Right ovary") && has("Left ovary"))
                }
                "Vessels and ureters" => assert!(has("Left ureter") && has("Right uterine artery")),
                "Vesico-uterine pouch" => assert!(has("Vesico-uterine pouch") && has("Urinary bladder")),
                "Pelvic floor" => assert!(has("Levator ani") && b.angles[1] < -1.),
                // 57 from the first import, and the urethra.
                "All" => assert_eq!(ids.len(), 58),
                _ => assert!(ids.len() < 58),
            }
        });
    }

    #[test]
    fn anatomical_boundaries() {
        for (_, items) in menus() {
            walk(items, &mut |name, scene| {
                let ids = members(&scene.rules);
                let has = |needle: &str| ids.iter().any(|&i| catalog().parts[i].name.contains(needle));
                // Both collecting-system references use the urinary switch.
                // A preset must not rely on the renderer to hide duplicates.
                // The pack also holds her abdominal ureters, which are not the separate pelvis.
                if has("renal pelvis") {
                    assert!(!has("ureter"), "{name}");
                }
                match name {
                    "Hearing overview" => {
                        assert_eq!(
                            ids.iter()
                                .filter(|&&i| catalog().parts[i].pack() == HEARING)
                                .count(),
                            12
                        );
                        assert!(has("tympanic membrane") && has("auditory tube"));
                    }
                    "VIII · Vestibulocochlear" => {
                        assert_eq!(ids.len(), 6);
                        assert!(
                            has("vestibulocochlear nerve") && has(" cochlear nerve") && has("vestibular nerve")
                        );
                    }
                    "Cochlear nuclei" => {
                        assert_eq!(ids.len(), 4);
                        assert!(has("anterior cochlear nucleus") && has("posterior cochlear nucleus"));
                    }
                    "Renal pelvis" => {
                        assert_eq!(ids.len(), 2);
                        assert!(has("Right renal pelvis") && has("Left renal pelvis"));
                    }
                    "Section view" => {
                        assert!(has("Right renal pelvis") && !has("Left renal pelvis"))
                    }
                    "Upper urinary tract" => assert!(has("Right ureter") && has("Left ureter")),
                    "Axillary" | "Axilla" | "Upper limb arteries" | "Deep upper limb" | "Terminal branches" => {
                        assert!(has(" axillary") && !has("maxillary"), "{name}");
                    }
                    "Coeliac trunk" => assert!(has(" gastric artery") && !has("epigastric")),
                    "Carpal tunnel" => assert!(has("retinaculum of wrist") && has("median nerve")),
                    "Tarsal tunnel" => assert!(has("retinaculum of ankle") && has("tibial nerve")),
                    "Thyroid and parathyroids" => {
                        assert!(has("Thyroid gland") && has("parathyroid"))
                    }
                    "Ventricles" => assert!(has("lateral ventricle") && !has("left ventricle")),
                    "Kidneys and vessels" => assert!(
                        has("Left kidney")
                            && has("Right kidney")
                            && has("renal vein")
                            && has("renal artery")
                            && !has("suprarenal")
                    ),
                    "Liver segments" => assert_eq!(ids.len(), 8),
                    "Lung segments" => assert_eq!(ids.len(), 19),
                    _ => {}
                }
            });
        }
    }
}
