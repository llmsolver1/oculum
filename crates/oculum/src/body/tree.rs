//! A scene is a set of mesh IDs, not the current visibility state. Switching a
//! layer off, expanding a branch or changing scope must not destroy that set.
use super::*;
#[derive(Default)]
pub(super) struct Tree {
    pub scene: Option<&'static str>,
    pub branch: Option<&'static str>,
    pub original: Vec<usize>,
    open: [bool; LAYER_COUNT],
    scope: [usize; LAYER_COUNT],
    suspended: [Vec<usize>; LAYER_COUNT],
    muted: [Vec<usize>; LAYER_COUNT],
}
const REGIONAL: &[&str] = &[
    "Skull",
    "Teeth",
    "Spine",
    "Bony thorax",
    "Upper limb",
    "Pelvis",
    "Lower limb",
];
const UPPER: &[&str] = &[
    "Upper limb overview",
    "Shoulder girdle and arm",
    "Elbow and forearm",
    "Hand",
];
const LOWER: &[&str] = &[
    "Lower limb overview",
    "Hip and thigh",
    "Knee and leg",
    "Foot",
];
const JOINTS: &[&str] = &[
    "Joints overview",
    "Upper limb",
    "Lower limb",
    "Spine and trunk",
    "Head and neck",
];
fn children(section: usize, name: &str) -> &'static [&'static str] {
    match (section, name) {
        (1, "Upper limb") => UPPER,
        (1, "Lower limb") => LOWER,
        (2, "Upper limb") => &["Upper limb joints", "Shoulder", "Elbow", "Wrist and hand"],
        (2, "Lower limb") => &["Lower limb joints", "Hip", "Knee", "Ankle and foot"],
        (2, "Spine and trunk") => &[
            "Spine and trunk joints",
            "Spinal joints",
            "Ribs",
            "Pelvic joints",
        ],
        (2, "Head and neck") => &["Head and neck joints", "TMJ"],
        _ => &[],
    }
}
const DENTAL: &[&str] = &[
    "Section view",
    "Whole tooth",
    "Enamel, dentine, cementum",
    "Pulp and canals",
    "Vessels and nerves",
    "Periodontium",
];
const AREAS: &[&str] = &[
    "Head and neck",
    "Thorax",
    "Abdomen and pelvis",
    "Upper limb",
    "Lower limb",
];
const ORDER: [usize; LAYER_COUNT] = [
    0, 1, 5, 3, 4, 15, 6, 12, 16, 17, 7, 8, 9, 13, 18, 10, 11, 2, 14,
];

fn any(n: &str, terms: &str) -> bool {
    terms.split('|').any(|term| n.contains(term))
}

// Named attachments and territories take precedence over a mesh's midpoint:
// shoulders lie inside the thoracic envelope and hands overlap the pelvis.
fn area(p: &Part) -> usize {
    let n = p.name.to_ascii_lowercase();
    let has = |terms| any(&n, terms);
    match p.layer {
        5 => return 1,
        9 | 13 => return 2,
        12 => return 0,
        15 if has("pudendal|ilio-|iliohypo|cauda") => return 2,
        15 => {
            return match nerve_group(&n) {
                "Cranial nerves" => 0,
                "Brachial plexus and upper limb" => 3,
                "Lumbosacral plexus and lower limb" => 4,
                _ => 1,
            };
        }
        // Keep the cervical slips of the erector spinae with the back,
        // and all three heads of pectoralis major with the thoracic wall.
        1 if has(
            "iliocostalis colli|longissimus colli| spinalis colli|levator scapulae|pectoralis|diaphragm",
        ) =>
        {
            return 1;
        }
        _ => {}
    }
    if has(
        "vertebra c|atlas (c1)|axis (c2)|disc c|pulposus c|nuchal|hyoid|capitis|colli muscle|scalenus|sternocleidomastoid|carotid|jugular|thyroid|pharynx|cervical|nasal|laryn",
    ) {
        return 0;
    }
    if has(
        "hip bone|sacrum|coccyx|sacro|pubic|obturator membrane|vertebra l|disc l|pulposus l|lumbar|lumborum|iliac |abdom|coccygeus|levator ani|anal sphincter|pubo-analis|psoas|iliacus|diaphragm|inguinal|epigastric|pudendal|suprarenal",
    ) {
        return 2;
    }
    if has(
        "clavicl|clavicular|scapula|humer|glenoid|coraco|conoid|trapezoid ligament|deltoid|spinatus|teres major|teres minor|brachial|axillary|ulna|radius|radial|wrist|carpal|hand|palmar|pollicis|forearm|elbow|cephalic vein|basilic|cubital",
    ) && !has("levator scapulae|pectoralis|brachiocephalic")
    {
        return 3;
    }
    if has(
        "femur|femor|acetabul|hip joint|frenula capsulae|triradiate|glute|piriformis|gemellus|obturator externus|obturator internus|fasciae latae|patella|tibi|fibul|plantar|ankle|foot|toe|knee|saphenous|popliteal",
    ) {
        return 4;
    }
    if has(
        "vertebra t|disc t|pulposus t| rib|sternum|xiphoid|intercostal|thorac|pectoralis|trapezius|serratus|rhomboid|pulmonary|lung|bronch|pleura|trachea",
    ) {
        return 1;
    }
    let mid = |k: usize| (p.bounds[0][k] + p.bounds[1][k]) * 0.5;
    let (x, y) = (mid(0).abs(), mid(1));
    if y > 1.425 {
        0
    } else if x > 0.155 && y > 0.55 {
        3
    } else if y > 1.135 {
        1
    } else if y < 0.79 {
        4
    } else {
        2
    }
}
fn nerve_group(n: &str) -> &'static str {
    if any(
        n,
        "brachial|radial|ulnar|median nerve|forearm|axillary|scapular|pectoral|musculocutaneous|subclavian|long thoracic|thoracodorsal",
    ) {
        "Brachial plexus and upper limb"
    } else if any(
        n,
        "femor|obturator|sciatic|tibial|sural|fibular|plantar|foot|saphenous|piriformis|gluteal|pudendal|ilio-|iliohypo|cauda",
    ) {
        "Lumbosacral plexus and lower limb"
    } else if any(n, "sympathetic|spinal|intercostal") {
        "Trunk nerves"
    } else {
        "Cranial nerves"
    }
}
fn joint_scene(name: &str) -> bool {
    name == "Joints overview"
        || JOINTS
            .iter()
            .any(|group| children(2, group).contains(&name))
}
fn belongs(p: &Part, name: &str) -> bool {
    if !p.detailed() {
        return false;
    }
    let n = p.name.to_lowercase();
    let has = |words| any(&n, words);
    if DENTAL.contains(&name) {
        let molar = n == "right lower first molar tooth";
        return match name {
            "Whole tooth" | "Section view" => molar,
            "Vessels and nerves" => molar || n.starts_with("right inferior alveolar"),
            "Periodontium" => molar || has("gingiva|mandible"),
            _ => false,
        };
    }
    if !matches!(p.layer, 0 | 2) {
        return false;
    }
    let tooth = has("molar|canine|incisor");
    let spine = has("atlas (c1)|axis (c2)|vertebra |sacrum|coccyx");
    if joint_scene(name) {
        let a = area(p);
        let y = (p.bounds[0][1] + p.bounds[1][1]) * 0.5;
        return match name {
            "Joints overview" => !tooth,
            "Upper limb joints" => a == 3,
            "Lower limb joints" => a == 4 || has("hip bone"),
            "Spine and trunk joints" => {
                spine || matches!(a, 1 | 2) || has("disc c|pulposus c|nuchal")
            }
            "Head and neck joints" => a == 0 && !tooth,
            "Spinal joints" => {
                spine
                    || has(
                        "intervertebral disc|nucleus pulposus|longitudinal ligament|interspinous|supraspinous|ligamenta flava|nuchal",
                    )
            }
            "Ribs" => a == 1 && (p.layer == 0 || has("costal|costotransverse| rib")),
            "Pelvic joints" => {
                has("hip bone|sacrum|coccyx|vertebra l5")
                    || (a == 2 && p.layer == 2 && !has("disc l|pulposus l"))
            }
            _ if n.starts_with("left ") => false,
            "TMJ" => has("mandible|temporal bone|mandibular"),
            "Shoulder" => a == 3 && (y > 1.2 || n.ends_with("humerus")),
            "Elbow" => {
                a == 3
                    && (if p.layer == 0 {
                        has("humerus|ulna|radius")
                    } else {
                        (0.92..1.2).contains(&y)
                    })
            }
            "Wrist and hand" => a == 3 && (y < 0.92 || has("right radius|right ulna")),
            "Hip" => has("hip bone|femur") || (p.layer == 2 && a == 4 && y > 0.7),
            "Knee" => {
                has("right femur|right patella|right tibia|right fibula")
                    || (p.layer == 2 && a == 4 && (0.15..0.7).contains(&y))
            }
            "Ankle and foot" => a == 4 && (y < 0.15 || has("right tibia|right fibula")),
            _ => false,
        };
    }
    if p.layer != 0 {
        return false;
    }
    match name {
        "Spine" => spine,
        "Skull" => area(p) == 0 && !tooth && !spine,
        "Teeth" => tooth,
        "Bony thorax" => has(" rib|sternum|manubrium|xiphoid|vertebra t"),
        "Pelvis" => has("hip bone|sacrum|coccyx"),
        "Upper limb overview" => area(p) == 3,
        "Shoulder girdle and arm" => has("humerus|clavicle|scapula"),
        "Elbow and forearm" => has("radius|ulna|humerus"),
        "Hand" => area(p) == 3 && !has("humerus|clavicle|scapula|radius|ulna"),
        "Lower limb overview" => area(p) == 4 || has("hip bone"),
        "Hip and thigh" => has("hip bone|femur"),
        "Knee and leg" => has("patella|tibia|fibula"),
        "Foot" => p.bounds[1][1] < 0.14,
        _ => false,
    }
}
fn choose(b: &mut Body, name: &'static str) {
    let ids: Vec<_> = catalog()
        .parts
        .iter()
        .enumerate()
        .filter_map(|(i, p)| belongs(p, name).then_some(i))
        .collect();
    if ids.is_empty() {
        return;
    }
    b.hidden.clear();
    b.listing = false;
    b.resources = false;
    b.landmarks = false;
    b.plane = if name == "Section view" { 3 } else { 0 };
    b.bone_opacity = 1.;
    b.isolate(ids);
    b.tree = Tree {
        scene: Some(name),
        original: std::mem::take(&mut b.tree.original),
        branch: b
            .tree
            .branch
            .filter(|group| children(b.subsection, group).contains(&name)),
        open: b.tree.open,
        ..Default::default()
    };
    b.angles = match name {
        "Spine" | "Spinal joints" => [-1.57, 0.],
        "Foot" => [0., 1.42],
        "TMJ" => [-1.2, 0.],
        _ => [0.; 2],
    };
    if name == "Spine" {
        b.half = 0.395;
    }
    if matches!(
        name,
        "TMJ" | "Shoulder" | "Elbow" | "Wrist and hand" | "Hip" | "Knee" | "Ankle and foot"
    ) {
        let soft: Vec<_> = b
            .tree
            .original
            .iter()
            .copied()
            .filter(|&i| catalog().parts[i].layer == 2)
            .collect();
        if !soft.is_empty() {
            b.focus(&soft);
            b.half = b.half.max(0.085);
        }
    }
    if UPPER.contains(&name) || children(2, "Upper limb").contains(&name) {
        b.region = 6;
    } else if LOWER.contains(&name) || children(2, "Lower limb").contains(&name) {
        b.region = 7;
    } else {
        b.region = match name {
            "Joints overview" => 0,
            "Spine" | "Spinal joints" | "Bony thorax" | "Ribs" | "Spine and trunk joints" => 3,
            "Pelvis" | "Pelvic joints" => 5,
            _ => 1,
        };
    }
}
fn scoped(b: &Body, layer: usize, scope: usize) -> Vec<usize> {
    let parts = &catalog().parts;
    let original = &b.tree.original;
    let mut group: Vec<_> = original
        .iter()
        .copied()
        .filter(|&i| parts[i].layer == layer)
        .collect();
    if scope == 0 && !group.is_empty() {
        return group;
    }
    // Regions follow the source structures, including multi-region presets.
    // For spine the context is the ribs and pelvic girdle, not the entire
    // head and abdomen containing the cervical and lumbar vertebrae.
    let spine = matches!(b.tree.scene, Some("Spine" | "Spinal joints"));
    let mut areas = [false; 5];
    for &i in original {
        areas[area(&parts[i])] = true;
    }
    if b.region != 0 && !spine && b.tree.scene != Some("Spine and trunk joints") {
        areas.fill(false);
        areas[[0, 0, 0, 1, 2, 2, 3, 4][b.region]] = true;
    }
    let mut result: Vec<_> = catalog()
        .parts
        .iter()
        .enumerate()
        .filter_map(|(i, p)| {
            if !p.primary() || p.layer != layer || !p.fits(b.variant) {
                return None;
            }
            let show = match scope {
                1 if spine && layer == 0 => {
                    belongs(p, "Spine")
                        || p.name.ends_with("hip bone")
                        || (p.name.ends_with(" rib") && !p.name.contains("cartilage"))
                }
                1 => {
                    !areas.contains(&true)
                        || areas[area(p)]
                        || (areas[4] && p.name.ends_with("hip bone"))
                }
                0 if spine && layer == 2 => belongs(p, "Spinal joints"),
                0 if !original.is_empty() => original.iter().any(|&id| {
                    let q = &parts[id];
                    (0..3).all(|k| {
                        p.bounds[1][k] >= q.bounds[0][k] - 0.015
                            && p.bounds[0][k] <= q.bounds[1][k] + 0.015
                    })
                }),
                _ => true,
            };
            show.then_some(i)
        })
        .collect();
    // Non-primary meshes (search, isolation) must also survive widening.
    result.append(&mut group);
    result.sort_unstable();
    result.dedup();
    result
}
fn current(b: &mut Body) -> Vec<usize> {
    let ids = b.visible();
    if b.tree.original.is_empty() && b.only.is_some() && b.region != 0 {
        b.tree.original = ids.clone();
        b.tree.original.extend_from_slice(&b.hidden);
    }
    ids
}
fn apply(b: &mut Body, mut ids: Vec<usize>) {
    ids.retain(|i| !b.hidden.contains(i));
    ids.sort_unstable();
    ids.dedup();
    b.selected = b.selected.filter(|i| ids.binary_search(i).is_ok());
    b.hover = None;
    b.only = Some(ids);
}
fn replace(b: &mut Body, layer: usize, scope: usize) {
    let mut ids = current(b);
    let add = scoped(b, layer, scope);
    if add.is_empty() {
        return;
    }
    ids.retain(|&i| catalog().parts[i].layer != layer);
    ids.extend(add);
    b.tree.scope[layer] = scope;
    b.tree.suspended[layer].clear();
    b.tree.muted[layer].clear();
    apply(b, ids);
}
pub fn toggle(b: &mut Body, layer: usize) {
    let mut ids = current(b);
    let mut saved = std::mem::take(&mut b.tree.suspended[layer]);
    let active = ids.iter().any(|&i| catalog().parts[i].layer == layer);
    if active {
        ids.retain(|&i| {
            if catalog().parts[i].layer != layer {
                return true;
            }
            saved.push(i);
            false
        });
        b.tree.suspended[layer] = saved;
    } else if !saved.is_empty() {
        ids.extend(saved);
    } else {
        let mut scope = b.tree.scope[layer];
        let mut add = scoped(b, layer, scope);
        // A remote layer (e.g. Heart from Hand) has no local intersections.
        // Enable the actual layer and show the scope that supplied it.
        while add.is_empty() && scope < 2 {
            scope += 1;
            add = scoped(b, layer, scope);
        }
        ids.extend(add);
        b.tree.scope[layer] = scope;
        b.tree.muted[layer].clear();
    }
    apply(b, ids);
}
fn disclose(b: &mut Body, layer: usize) {
    b.tree.open[layer] = !b.tree.open[layer];
    if b.tree.open[layer] && b.mask() & (1 << layer) == 0 {
        if b.tree.suspended[layer].is_empty()
            && !b.tree.original.is_empty()
            && !b
                .tree
                .original
                .iter()
                .any(|&i| catalog().parts[i].layer == layer)
        {
            b.tree.scope[layer] = 1;
        }
        toggle(b, layer);
    }
}
pub(crate) fn node(
    label: impl Into<String>,
    selected: bool,
    leaf: bool,
    action: impl Fn(&mut AppState) + 'static,
) -> El {
    let label = label.into();
    let bg = match (selected, leaf) {
        (true, true) => GOLD,
        (true, false) => ACCENT_DIM,
        _ => CARD,
    };
    el().role("button")
        .key(format!("tree-node-{label}"))
        .focusable(true)
        .label(label.clone())
        .px(if leaf { 7. } else { 9. })
        .min_h(if leaf { 26. } else { 28. })
        .max_w(174.)
        .py(4.)
        .radius(7.)
        .center_y()
        .fill(bg)
        .hover_fill(if selected { bg } else { CARD_HI })
        .border(1., if selected { bg } else { BORDER })
        .child(
            txt(
                label,
                if leaf { 9.8 } else { 10.3 },
                if selected { 650. } else { 500. },
                if selected && leaf {
                    BG
                } else if selected {
                    ACCENT_INK
                } else {
                    PANEL_TEXT
                },
            )
            .min_w(0.)
            .max_w(if leaf { 128. } else { 132. })
            .wrap(),
        )
        .on_press(move |s: &mut AppState, tx: &mut Tx| {
            action(s);
            tx.instant();
        })
}
pub(super) fn group(
    title: &'static str,
    count: usize,
    open: bool,
    depth: usize,
    action: impl Fn(&mut AppState) + 'static,
) -> El {
    let suffix = if count == 0 {
        String::new()
    } else {
        format!("{count} ")
    };
    node(title, open, false, action)
        .px(7.)
        .gap(5.)
        .max_w(if depth == 2 { 181. } else { 168. })
        .child(txt(
            format!("{suffix}{}", if open { "⌃" } else { "⌄" }),
            9.,
            600.,
            if open { GOLD } else { MUTED },
        ))
}
pub(crate) fn level(depth: usize, title: &str, items: El) -> El {
    let ink = Color::srgb(0xc8ad76);
    let mut line = rune::Shape::new().line([0., 12.], [9., 12.], 1., rune::LineCap::Butt, ink);
    for y in (0..500).step_by(4) {
        line = line.line(
            [0.5, y as f32],
            [0.5, (y + 2) as f32],
            1.,
            rune::LineCap::Butt,
            ink.alpha(0.7),
        );
    }
    col()
        .key(format!("tree-level-{depth}"))
        .w_full()
        .pl(10. + (depth - 2).min(4) as f32 * 14.)
        .child(
            col()
                .w_full()
                .pl(14.)
                .py(6.)
                .gap(7.)
                .clip_rounded(0.)
                .child(if depth == 2 {
                    el().absolute(0., 0.).w(1.).h_full().fill(ink.alpha(0.58))
                } else {
                    rune::canvas(line).absolute(0., 0.).size(10., 500.)
                })
                .child(
                    eyebrow(format!("{depth}  ·  {}", title.to_uppercase()))
                        .w_full()
                        .wrap()
                        .color(ink),
                )
                .child(items),
        )
}
#[cfg(all(feature = "review", target_arch = "wasm32"))]
pub(super) fn review(cases: &mut review::Cases) {
    for (section, names) in [(1, REGIONAL), (2, JOINTS), (3, DENTAL)] {
        for &parent in names {
            let group = children(section, parent);
            let branch = (!group.is_empty()).then_some(parent);
            let leaves = if group.is_empty() {
                std::slice::from_ref(&parent)
            } else {
                group
            };
            for &name in leaves {
                // These are explanatory labels, not destinations in leaves().
                if matches!(name, "Enamel, dentine, cementum" | "Pulp and canals") {
                    continue;
                }
                cases.add("skeleton", name, move |b| {
                    b.load_system(0);
                    b.subsection = section;
                    b.tree.branch = branch;
                    choose(b, name);
                    b.tree.scene == Some(name)
                });
            }
        }
    }
}

fn leaves(b: &Body, names: &[&'static str]) -> El {
    let mut row = row().w_full().flex_wrap().gap(4.);
    for &name in names {
        let group = children(b.subsection, name);
        let open = b.tree.branch == Some(name);
        let label = match name {
            "Upper limb overview"
            | "Lower limb overview"
            | "Joints overview"
            | "Upper limb joints"
            | "Lower limb joints"
            | "Spine and trunk joints"
            | "Head and neck joints" => "Overview",
            "Spinal joints" => "Spine",
            "Pelvic joints" => "Pelvis",
            _ => name,
        };
        if matches!(name, "Enamel, dentine, cementum" | "Pulp and canals") {
            row = row.child(node(name, false, true, move |s| {
                micro::open(s, 0, usize::from(name == "Pulp and canals"))
            }));
            continue;
        }
        row = row.child(if group.is_empty() {
            node(label, b.tree.scene == Some(name), true, move |s| {
                choose(&mut s.body, name);
                s.dissect = false;
            })
        } else {
            self::group(name, group.len(), open, 3, move |s| {
                s.body.tree.branch = (!open).then_some(name)
            })
        });
    }
    row
}
pub fn skeleton(b: &Body) -> El {
    let mut choices = row().w_full().gap(5.).flex_wrap().child(node(
        "Overview",
        b.tree.scene.is_none(),
        false,
        |s| {
            s.body.load_system(0);
            s.dissect = false;
        },
    ));
    let menus = ["Bones by region", "Joints", "Tooth structure"];
    for (i, name) in menus.into_iter().enumerate() {
        let expanded = b.subsection == i + 1;
        choices = choices.child(group(name, 0, expanded, 2, move |s| {
            s.body.subsection = if expanded { 0 } else { i + 1 };
            s.body.tree.branch = None;
        }));
    }
    let mut tree = col().w_full().gap(7.).child(level(2, "Skeleton", choices));
    if b.subsection > 0 {
        let names = match b.subsection {
            1 => REGIONAL,
            2 => JOINTS,
            _ => DENTAL,
        };
        let mut section = col().w_full().gap(8.).child(leaves(b, names));
        if b.subsection == 3 {
            section = section.child(
                txt(
                    "Enamel and pulp open as annotated teaching sections.",
                    10.,
                    500.,
                    MUTED,
                )
                .wrap(),
            );
        }
        let title = b.tree.scene.filter(|name| {
            names.contains(name)
                || names
                    .iter()
                    .any(|g| children(b.subsection, g).contains(name))
        });
        section = section.child(txt(title.unwrap_or("Choose a scene"), 10.2, 550., MUTED));
        tree = tree.child(level(3, menus[b.subsection - 1], section));
        if let Some(group) = b.tree.branch {
            tree = tree.child(level(4, group, leaves(b, children(b.subsection, group))));
        }
    }
    tree
}

pub(super) fn panel(b: &Body, content: El) -> El {
    let mut tree = col()
        .w_full()
        .gap(10.)
        .child(system_picker(b))
        .child(content);
    if b.mask() & 1 != 0 && (b.tree.scene.is_some() || b.mask() != 1 || b.system == 1) {
        let value = b.bone_opacity;
        tree = tree.child(
            row()
                .gap(8.)
                .w_full()
                .h(28.)
                .center_y()
                .child(txt("Bones", 10.6, 500., PANEL_TEXT))
                .child(
                    el().grow(1.)
                        .h(26.)
                        .center_y()
                        .role("slider")
                        .label("Bone opacity")
                        .focusable(true)
                        .range_value(value as f64, 0., 1.)
                        .range_step(0.01)
                        .on_step(|s: &mut AppState, n, _| {
                            s.body.bone_opacity =
                                (s.body.bone_opacity + n as f32 * 0.01).clamp(0., 1.)
                        })
                        .on_drag(|s: &mut AppState, d: &mut Drag, tx: &mut Tx| {
                            match d.phase {
                                Phase::Down => {
                                    d.data = s.body.bone_opacity;
                                    s.body.bone_opacity = (d.x / d.w.max(1.)).clamp(0., 1.);
                                }
                                Phase::Move => {
                                    s.body.bone_opacity = (d.x / d.w.max(1.)).clamp(0., 1.);
                                }
                                Phase::Up if d.cancelled() => {
                                    s.body.bone_opacity = d.data;
                                }
                                Phase::Up => {}
                            }
                            tx.instant();
                        })
                        .child(
                            el().grow(value)
                                .h(5.)
                                .fill(Color::srgb(0xd0bb92))
                                .radius(3.),
                        )
                        .child(el().size(14., 14.).radius(7.).fill(Color::srgb(0xd0bb92)))
                        .child(el().grow(1. - value).h(5.).fill(BORDER_HI).radius(3.)),
                )
                .child(txt(format!("{:.0} %", value * 100.), 10., 600., TEXT)),
        );
    }
    tree.child(rule_line()).child(
        row()
            .w_full()
            .h(28.)
            .justify_between()
            .center_y()
            .role("button")
            .focusable(true)
            .label("Layers")
            .child(txt("LAYERS", 10.3, 650., PANEL_TEXT))
            .child(txt(if b.layers { "⌄" } else { "›" }, 14., 550., TEXT))
            .on_press(|s: &mut AppState| s.body.layers = !s.body.layers),
    )
}
// The two atlas packs don't have identical coverage to the reference.
// Build badges and actions from exactly the same non-overlapping mesh sets.
struct Group {
    name: &'static str,
    ids: Vec<usize>,
}
fn category(p: &Part) -> &'static str {
    if p.pack() == 35 {
        return "Ear";
    }
    if p.pack() == 36 {
        return "Renal pelvis";
    }
    let n = p.name.to_ascii_lowercase();
    let has = |words| any(&n, words);
    match p.layer {
        3 if has("coronary|interventricular|of heart") => "Coronary arteries",
        3 if has("pulmonary|lung") => "Pulmonary arteries",
        3 if has(
            "communicating artery|meningeal|basilar|cerebral artery (m1|anterior cerebral artery|posterior cerebral artery",
        ) =>
        {
            "Cerebral arterial circle and meningeal arteries"
        }
        3 if has(
            "cerebr|cerebell|sulcus|gyrus|striate|callos|frontobasal|parietal|prefrontal|postcentral|temporal branch|temporo-occipital",
        ) =>
        {
            "Cerebral and meningeal arteries"
        }
        4 if has("coronary|cardiac|ventricle") => "Veins of the heart",
        4 if has("pulmonary|lung") => "Pulmonary veins",
        4 if has("sinus|basilar venous") => "Venous sinuses and veins of the brain",
        5 if has("papillary") => "Papillary muscles",
        5 if has("leaflet|valve") => "Valves",
        5 => "Cavities",
        6 if has("dura|falx|tentorium") => "Meninges",
        6 if has("ventric|aqueduct|choroid plexus") => "Ventricles and CSF",
        6 if has(
            "spinal cord|horn of|intermediolateral|intermediomedial|intermediate substance|nucleus proprius|central canal|spinal reticular|fasciculus proprius",
        ) =>
        {
            "Spinal cord"
        }
        6 if has("tract|fasciculus|commissure|fornix|stria medullaris") => "White matter",
        6 if has(
            "cerebell|vermis|flocculus|quadrangular lobule|semilunar lobule|culmen|declive|central lobule|gracile lobule|biventral lobule",
        ) =>
        {
            "Cerebellum"
        }
        6 if has(
            "medulla oblongata|midbrain|pons|olive|colliculus|peduncle|nerve|ambiguus|salivatory|vestibular nuclei",
        ) =>
        {
            "Brainstem"
        }
        6 if has(
            "nucleus|putamen|pallidus|thalamus|geniculate|habenula|amygdaloid|septal nuclei|mamillary",
        ) =>
        {
            "Grey nuclei"
        }
        6 if has("insula") => "Insula",
        6 if has("cingulate|hippocamp") => "Limbic lobe",
        6 if has(
            "frontal|precentral|orbital|straight gyrus|olfactory|frontopolar|paracentral| central sulcus|lat_fis-ant",
        ) =>
        {
            "Frontal lobe"
        }
        6 if has("parietal|postcentral|precuneus|angular gyrus|supramarginal|jensen") => {
            "Parietal lobe"
        }
        6 if has("temporal|lat_fis-post|collateral sulcus") => "Temporal lobe",
        6 if has("occipital|cuneus|calcarine|lingual|lunate") => "Occipital lobe",
        6 => "Corpus callosum and other",
        7 if has("nasal septal|alar cartilage") => "Nasal cartilages",
        7 if has("segmental bronch") => "Segmental bronchi",
        7 if has("bronch") => "Main and lobar bronchi",
        7 if has("pleura") => "Pleura",
        7 if has("lung") => "Lobes and segments",
        7 => "Larynx, pharynx, trachea",
        8 if has("parotid|submandibular|sublingual") => "Salivary glands",
        8 if has("gingiva|palate|pharynx|tongue") => "Mouth and pharynx",
        8 if has("oesophagus|stomach") => "Oesophagus and stomach",
        8 if has("liver") => "Liver and segments",
        8 if has("bile|pancrea|gallbladder") => "Biliary tract and pancreas",
        8 if has("omentum|meso-appendix|mesocolon") => "Peritoneum",
        8 => "Intestines",
        9 if has("kidney") => "Kidney",
        9 if has("ureter") => "Ureter",
        9 if has("urethra") => "Urethra",
        9 => "Bladder",
        10 if has("inferior parathyroid") => "Inferior parathyroid gland",
        10 if has("superior parathyroid") => "Superior parathyroid gland",
        10 if has("suprarenal") => "Adrenal gland",
        10 if has("adeno") => "Adenohypophysis",
        10 if has("neuro") => "Neurohypophysis",
        10 if has("pineal") => "Pineal gland",
        10 => "Thyroid gland",
        11 if has("spleen|thymus|tonsil") => "Spleen, thymus, tonsils",
        12 if has("lacrimal") => "Lacrimal apparatus",
        12 => "Eye",
        13 if has("cavernosum") => "Corpus cavernosum of penis",
        13 if has("spongiosum") => "Corpus spongiosum of penis",
        13 if has("deferens") => "Vas deferens",
        13 if has("ejaculatory") => "Ejaculatory duct",
        13 if has("epididymis") => "Epididymis",
        13 if has("glans") => "Glans penis",
        13 if has("prostate") => "Prostate",
        13 if has("seminal") => "Seminal vesicle",
        13 => "Testis",
        14 if has("skin") => "Skin",
        14 if has("hair|eyebrow") => "Hair",
        14 => "Lip",
        15 => nerve_group(&n),
        _ => AREAS[area(p)],
    }
}
/// The regions of a layer in the male (0) or female (1) body.
fn groups(layer: usize, variant: u8) -> &'static [Group] {
    static GROUPS: [OnceLock<[Vec<Group>; LAYER_COUNT]>; 2] = [OnceLock::new(), OnceLock::new()];
    &GROUPS[usize::from(variant.min(1))].get_or_init(|| {
        let mut groups: [Vec<Group>; LAYER_COUNT] = Default::default();
        for (i, p) in catalog().parts.iter().enumerate() {
            if !p.primary() || p.layer == 0 || !p.fits(variant) {
                continue;
            }
            let name = category(p);
            let row = &mut groups[p.layer];
            if let Some(g) = row.iter_mut().find(|g| g.name == name) {
                g.ids.push(i);
            } else {
                row.push(Group { name, ids: vec![i] });
            }
        }
        for row in &mut groups {
            row.sort_by_key(|g| AREAS.iter().position(|&a| a == g.name).map_or(0, |i| i + 1));
        }
        groups
    })[layer]
}
fn toggle_group(b: &mut Body, layer: usize, group: &Group) {
    let mut ids = current(b);
    let contains = |i: &usize| group.ids.binary_search(i).is_ok();
    let saved = &mut b.tree.muted[layer];
    if ids.iter().any(contains) {
        ids.retain(|i| {
            if !contains(i) {
                return true;
            }
            saved.push(*i);
            false
        });
    } else {
        let before = ids.len();
        for cache in [saved, &mut b.tree.suspended[layer]] {
            cache.retain(|i| {
                if !contains(i) {
                    return true;
                }
                ids.push(*i);
                false
            });
        }
        if ids.len() == before {
            ids.extend_from_slice(&group.ids);
        }
    }
    apply(b, ids);
}
fn eye(enabled: bool, partial: bool) -> El {
    let ink = if !enabled {
        MUTED
    } else if partial {
        GOLD
    } else {
        PANEL_TEXT
    };
    let mut shape = rune::Shape::new().rounded_rect([6., 4., 4., 4.], 2., ink);
    for sign in [-1., 1.] {
        let mut prev = [1., 6.];
        for i in 1..=12 {
            let t = i as f32 / 12.;
            let next = [
                1. + 14. * t,
                6. + sign * 4.6 * (std::f32::consts::PI * t).sin(),
            ];
            shape = shape.line(prev, next, 1.2, rune::LineCap::Round, ink);
            prev = next;
        }
    }
    if !enabled {
        shape = shape.line([1., 0.5], [15., 11.5], 1.5, rune::LineCap::Round, ink);
    }
    rune::canvas(shape).size(16., 12.)
}
pub fn layers(b: &Body) -> El {
    let mut layers = col().w_full().gap(3.);
    let mut visible = b.visible();
    visible.sort_unstable();
    let mask = b.mask();
    for layer in ORDER {
        let title = match layer {
            0 => "Skeleton",
            6 => "Brain and spinal cord",
            12 => "Eye and ear",
            13 => "Genital",
            15 => "Nerves",
            2 => "Joints",
            _ => LAYERS[layer].1,
        };
        let active = mask & (1 << layer) != 0;
        let open = b.tree.open[layer];
        let toggle = el()
            .size(34., 20.)
            .radius(10.)
            .fill(if active {
                Color::srgb(0x23c765)
            } else {
                BORDER_HI
            })
            .child(
                el().absolute(if active { 16. } else { 2. }, 2.)
                    .size(16., 16.)
                    .radius(8.)
                    .fill(Color::WHITE),
            );
        let editing = active && b.opacity_editor == Some(layer);
        let mut entry = col().key(format!("layer-{layer}")).w_full().child(
            row()
                .key("layer-header")
                .w_full()
                .gap(5.)
                .center_y()
                .child(
                    row()
                        .grow(1.)
                        .min_w(0.)
                        .h(34.)
                        .center_y()
                        .gap(9.)
                        .role("switch")
                        .label(title)
                        .focusable(true)
                        .child(
                            el().size(10., 10.)
                                .radius(5.)
                                .fill(Color::srgb(LAYERS[layer].2)),
                        )
                        .child(
                            txt(title, 11., 550., if active { TEXT } else { MUTED })
                                .grow(1.)
                                .min_w(0.)
                                .wrap(),
                        )
                        .child(toggle)
                        .on_press(move |s: &mut AppState| self::toggle(&mut s.body, layer)),
                )
                .child(if active {
                    let value = if layer == 0 {
                        b.bone_opacity
                    } else {
                        b.opacity[layer]
                    };
                    el().size(28., 30.)
                        .center()
                        .radius(7.)
                        .role("button")
                        .label(format!("{title} opacity"))
                        .focusable(true)
                        .hover_fill(CARD_HI)
                        .child(txt(
                            if value >= 0.999 {
                                "◐".to_string()
                            } else {
                                format!("{:.0}%", value * 100.)
                            },
                            if value >= 0.999 { 15. } else { 9. },
                            600.,
                            if b.opacity_editor == Some(layer) {
                                GOLD
                            } else {
                                PANEL_TEXT
                            },
                        ))
                        .on_press(move |s: &mut AppState, tx: &mut Tx| {
                            s.body.opacity_editor = (!editing).then_some(layer);
                            tx.motion_curve(rune::Curve::ease_in_out(0.16));
                        })
                } else {
                    el().w(28.)
                })
                .child(if layer == 0 {
                    el().size(26., 30.)
                } else {
                    el().size(26., 30.)
                        .center()
                        .role("button")
                        .label(format!("{title} regions"))
                        .focusable(true)
                        .child(txt(if open { "⌄" } else { "›" }, 14., 600., PANEL_TEXT))
                        .on_press(move |s: &mut AppState| disclose(&mut s.body, layer))
                }),
        );
        if active {
            let value = if layer == 0 {
                b.bone_opacity
            } else {
                b.opacity[layer]
            };
            let set = move |b: &mut Body, x: f32| {
                let value = (x.clamp(0., 1.) * 100.).round() * 0.01;
                if layer == 0 {
                    b.bone_opacity = value;
                } else {
                    b.opacity[layer] = value;
                }
            };
            let get = move |b: &Body| if layer == 0 { b.bone_opacity } else { b.opacity[layer] };
            // Animate the clip height, not the slider or its siblings' identities.
            let reveal = el()
                .key("opacity-reveal")
                .w_full()
                .h(if editing { 35. } else { 0. })
                .clip_rounded(0.);
            let reveal = if editing {
                reveal
            } else {
                reveal.inert().a11y_hidden()
            };
            entry = entry.child(
                reveal.child(
                    row()
                        .absolute(0., 0.)
                        .w_full()
                        .h(32.)
                        .gap(6.)
                        .center_y()
                        .child(txt("Opacity", 10., 550., TEXT))
                        .child(
                            el().grow(1.)
                                .h(30.)
                                .center_y()
                                .role("slider")
                                .focusable(true)
                                .label(format!("{title} transparency control"))
                                .range_value(value as f64, 0., 1.)
                                .range_step(0.01)
                                .on_step(move |s: &mut AppState, n, _| {
                                    set(&mut s.body, value + n as f32 * 0.01)
                                })
                                .on_drag(move |s: &mut AppState, d: &mut Drag, tx: &mut Tx| {
                                    match d.phase {
                                        Phase::Down => {
                                            d.data = get(&s.body);
                                            set(&mut s.body, (d.x - 7.) / (d.w - 14.).max(1.));
                                        }
                                        Phase::Move => {
                                            set(&mut s.body, (d.x - 7.) / (d.w - 14.).max(1.));
                                        }
                                        Phase::Up if d.cancelled() => set(&mut s.body, d.data),
                                        Phase::Up => {}
                                    }
                                    s.body.dragging = !d.cancelled()
                                        && matches!(d.phase, Phase::Down | Phase::Move);
                                    tx.instant();
                                })
                                .child(el().grow(value).h(4.).radius(2.).fill(GOLD))
                                .child(el().size(14., 14.).radius(7.).fill(GOLD))
                                .child(el().grow(1. - value).h(4.).radius(2.).fill(BORDER_HI)),
                        )
                        .child(txt(format!("{:.0}%", value * 100.), 10., 600., TEXT).w(34.)),
                ),
            );
        }
        layers = layers.child(entry);
        if active
            && !open
            && !b.tree.original.is_empty()
            && (b.tree.scene.is_some() || b.region != 0)
        {
            let mut scopes = row().w_full().gap(2.).padding(3.).radius(10.).fill(CARD);
            for (i, name) in ["Scene", "Region", "Whole body"].into_iter().enumerate() {
                let selected = b.tree.scope[layer] == i;
                scopes = scopes.child(
                    el().grow([0.8, 1., 1.35][i])
                        .h(24.)
                        .px(4.)
                        .radius(7.)
                        .role("button")
                        .focusable(true)
                        .label(name)
                        .center()
                        .fill(if selected {
                            Color::srgb(0xe4c995)
                        } else {
                            CARD
                        })
                        .hover_fill(if selected { ACCENT } else { CARD_HI })
                        .child(txt(name, 9.3, 600., if selected { BG } else { TEXT }))
                        .on_press(move |s: &mut AppState| replace(&mut s.body, layer, i)),
                );
            }
            layers = layers.child(scopes.key(format!("layer-scopes-{layer}")));
        }
        if open {
            let mut sub = col()
                .w_full()
                .pl(12.)
                .border_sides([0., 0., 0., 1.], BORDER_HI);
            for group in groups(layer, b.variant) {
                let count = group
                    .ids
                    .iter()
                    .filter(|id| visible.binary_search(id).is_ok())
                    .count();
                let enabled = count > 0;
                sub = sub.child(
                    row()
                        .w_full()
                        .min_h(30.)
                        .center_y()
                        .gap(4.)
                        .child(
                            el().size(24., 28.)
                                .center()
                                .role("button")
                                .focusable(true)
                                .label(format!(
                                    "{} {}",
                                    if enabled { "Hide" } else { "Show" },
                                    group.name
                                ))
                                .child(eye(enabled, count != group.ids.len()))
                                .on_press(move |s: &mut AppState| {
                                    toggle_group(&mut s.body, layer, group)
                                }),
                        )
                        .child(
                            row()
                                .grow(1.)
                                .min_w(0.)
                                .center_y()
                                .gap(4.)
                                .role("button")
                                .focusable(true)
                                .label(group.name)
                                .child(txt(group.name, 10., 550., TEXT).grow(1.).min_w(0.).wrap())
                                .child(txt(group.ids.len().to_string(), 9.2, 550., MUTED))
                                .on_press(move |s: &mut AppState| {
                                    let b = &mut s.body;
                                    if !enabled {
                                        toggle_group(b, layer, group);
                                    }
                                    let focus: Vec<_> = b
                                        .visible()
                                        .into_iter()
                                        .filter(|id| group.ids.binary_search(id).is_ok())
                                        .collect();
                                    if !focus.is_empty() {
                                        b.focus(&focus);
                                    }
                                }),
                        ),
                );
            }
            layers = layers.child(sub.key(format!("layer-regions-{layer}")));
        }
    }
    layers
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skeleton_controls_reach_every_scene() {
        let mut rt = rune::Runtime::new(
            AppState::new(),
            |s, _| col().w(242.).child(system_tree(&s.body)),
            (242., 2200.),
            rune::Env::new(true, 1.),
        );
        rt.frame(0.);
        let mut visited = 0;
        for (i, (label, items)) in [
            ("Bones by region", REGIONAL),
            ("Joints", JOINTS),
            ("Tooth structure", DENTAL),
        ]
        .into_iter()
        .enumerate()
        {
            rt.click_by_role_in("tree-level-2", "button", label);
            for &name in items {
                let nested = children(i + 1, name);
                let leaf = |n: &'static str| match n {
                    "Spinal joints" => "Spine",
                    "Pelvic joints" => "Pelvis",
                    s if s.ends_with(" overview") || s.ends_with(" joints") => "Overview",
                    _ => n,
                };
                rt.click_by_role_in("tree-level-3", "button", leaf(name));
                if nested.is_empty() {
                    if matches!(name, "Enamel, dentine, cementum" | "Pulp and canals") {
                        assert!(rt.state.body.micro.active);
                        rt.state.body.micro.active = false;
                    } else {
                        assert_eq!(rt.state.body.tree.scene, Some(name));
                    }
                    visited += 1;
                } else {
                    for &target in nested {
                        rt.click_by_role_in("tree-level-4", "button", leaf(target));
                        assert_eq!(rt.state.body.tree.scene, Some(target));
                        visited += 1;
                    }
                }
            }
        }
        assert_eq!(visited, 34);
    }

    #[test]
    fn spine_scopes_survive_zoom_and_dissection() {
        let mut b = Body::new();
        choose(&mut b, "Spine");
        let spine = b.visible();
        assert_eq!(spine.len(), 26);
        let joints = scoped(&b, 2, 0);
        b.focus(&spine[..1]);
        assert_eq!(scoped(&b, 2, 0), joints);
        replace(&mut b, 0, 1);
        let region = b.visible();
        assert_eq!(region.len(), 52);
        assert!(spine.iter().all(|i| region.contains(i)));
        replace(&mut b, 0, 2);
        assert_eq!(b.visible().len(), 250);
        replace(&mut b, 0, 0);
        assert_eq!(b.visible(), spine);
        b.hide(spine[0]);
        toggle(&mut b, 0);
        toggle(&mut b, 0);
        assert_eq!(b.visible(), spine[1..]);
        assert_eq!(b.hidden, [spine[0]]);
    }

    #[test]
    fn disclosure_activates_and_restores_exact_groups() {
        let mut b = Body::new();
        choose(&mut b, "Spine");
        disclose(&mut b, 1);
        let mixed = b.visible();
        assert!(b.tree.open[1] && mixed.len() > 26);
        let head = &groups(1, 0)[0];
        toggle_group(&mut b, 1, head);
        let partial = b.visible();
        assert_eq!(mixed.len() - partial.len(), head.ids.len());
        toggle(&mut b, 1);
        assert!(b.tree.open[1]);
        assert_eq!(b.visible(), b.tree.original);
        toggle(&mut b, 1);
        assert_eq!(b.visible(), partial);
        toggle_group(&mut b, 1, head);
        assert_eq!(b.visible(), mixed);
    }

    #[test]
    fn regional_badges_partition_the_catalog() {
        let mut b = Body::new();
        for v in [1, 0] {
            b.variant = v;
            for layer in ORDER.into_iter().skip(1) {
                let mut ids: Vec<_> = groups(layer, v)
                    .iter()
                    .flat_map(|g| g.ids.iter().copied())
                    .collect();
                ids.sort_unstable();
                assert_eq!(ids, scoped(&b, layer, 2), "{v} {}", LAYERS[layer].1);
            }
        }
        for (name, count) in [
            ("Hand", 54),
            ("Foot", 54),
            ("Upper limb overview", 64),
            ("Lower limb overview", 64),
        ] {
            assert_eq!(
                catalog().parts.iter().filter(|p| belongs(p, name)).count(),
                count,
                "{name}"
            );
        }
    }
}
