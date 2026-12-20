//! Regional dissections and illustrative joint motion for the detailed atlas.
use super::*;
mod labels;
mod movement;
mod regions;
#[cfg(test)]
mod tests;
pub(super) use labels::labels;
pub(super) use movement::controller;
use movement::{GROUPS, MOTIONS, movement};
use regions::{REGIONAL, regional, views};

#[derive(Default, Clone)]
pub(super) struct Explorer {
    pub scene: Option<&'static str>,
    pub motion: Option<usize>,
    pub playing: bool,
    pub(super) progress: f32,
    speed: usize,
    last: f64,
    reverse: bool,
    both: bool,
    expanded: bool,
    lesson: usize,
    branch: Option<(usize, usize)>,
    preset: Option<(usize, usize)>,
    view: usize,
    labels: bool,
}
impl Explorer {
    pub(super) fn hold(&mut self, t: f64) {
        self.last = t;
    }
}
fn matches(name: &str, terms: &str) -> bool {
    terms.split('|').any(|term| name.contains(term))
}

// Tint the visible pixels at presentation time. Even when a replay drops
// samples, the colours follow the exact phase selected in the controller.
#[cfg(any(test, target_arch = "wasm32"))]
pub(super) fn highlight(b: &Body, rgba: &mut [u8], ids: &[u8]) {
    let parts = &catalog().parts;
    let mut gold = vec![false; parts.len() + 1];
    for &id in &b.tree.original {
        gold[id + 1] = b.muscle.is_prime(&parts[id]);
    }
    for (pixel, hit) in rgba.chunks_exact_mut(4).zip(ids.chunks_exact(4)) {
        if hit == [0; 4] {
            continue;
        }
        let id = u32::from_le_bytes(hit.try_into().unwrap()) as usize;
        if gold.get(id) == Some(&true) {
            // Retain shadows and fibre detail across all three model styles.
            let light = (2 * pixel[0] as u16 + pixel[1] as u16 + pixel[2] as u16) / 4;
            pixel[0] = (118 + light).min(255) as u8;
            pixel[1] = (68 + light * 3 / 4).min(255) as u8;
            pixel[2] = (10 + light / 3) as u8;
        }
    }
}
fn center(p: &Part) -> [f32; 3] {
    std::array::from_fn(|i| (p.bounds[0][i] + p.bounds[1][i]) * 0.5)
}
/// Rigid segments use the entire bone's assignment, never the individual
/// vertex position. Soft tissue gets a separate blending envelope per limb.
pub fn segment(p: &Part) -> u32 {
    let [x, y, _] = center(p);
    let n = &p.name;
    if p.layer == 0 {
        if n.ends_with("humerus") {
            1
        } else if n.ends_with("radius") || n.ends_with("ulna") {
            2
        } else if x.abs() > 0.19 && y > 0.55 && y < 0.92 {
            3
        } else if n.ends_with("femur") || n.ends_with("patella") {
            4
        } else if n.ends_with("fibula") || n.ends_with("tibia") {
            5
        } else if y < 0.12 {
            6
        } else {
            0
        }
    } else if y < 0.54 || (y < 1.01 && x.abs() < 0.17) {
        8
    } else {
        7
    }
}
fn reset(b: &mut Body) {
    b.phone = phone::Sheet::None;
    b.previous = None;
    b.error = None;
    b.tree = Default::default();
    b.compare_mode = false;
    b.compare = None;
    b.adding = false;
    b.landmarks = false;
    b.cut = 0.;
    b.hidden.clear();
    b.only = None;
    b.selected = None;
    b.hover = None;
    b.listing = false;
    b.resources = false;
    b.plane = 0;
    b.bone_opacity = 1.;
    b.muscle = Explorer {
        branch: b.muscle.branch,
        ..Default::default()
    };
}
fn disclosure(group: usize, index: usize) -> Option<(usize, &'static str)> {
    match (group, index) {
        (3, 3..=4) => Some((3, "Arm (2)")),
        (3, 5..=6) => Some((5, "Forearm (2)")),
        (4, 2..=4) => Some((2, "Thigh (3)")),
        (4, 5..=7) => Some((5, "Leg (3)")),
        _ => None,
    }
}
fn destination(
    title: &'static str,
    selected: bool,
    action: impl Fn(&mut AppState) + 'static,
) -> El {
    tree::node(title, selected, true, action)
}
#[cfg(all(feature = "review", target_arch = "wasm32"))]
pub(super) fn review(cases: &mut review::Cases) {
    cases.add("muscles", "Attachments", |b| {
        b.load_system(1);
        reset(b);
        b.subsection = 2;
        b.muscle.scene = Some("Attachments");
        b.region(7);
        b.pivot[1] = 0.5;
        b.half = 0.65;
        b.only = Some(
            catalog()
                .parts
                .iter()
                .enumerate()
                .filter_map(|(i, p)| (p.detailed() && matches!(p.layer, 0 | 14)).then_some(i))
                .collect(),
        );
        true
    });
    for (g, &(region, entries)) in REGIONAL.iter().enumerate() {
        for (i, &(name, _)) in entries.iter().enumerate() {
            let options = views(name);
            for v in 0..options.len().max(1) {
                let mut title = format!("{region} / {name}");
                if let Some(view) = options.get(v) {
                    title.push_str(&format!(" / {view}"));
                }
                cases.add("muscles", title, move |b| {
                    b.load_system(1);
                    b.subsection = g + 3;
                    b.muscle.branch = disclosure(g, i).map(|(first, _)| (g, first));
                    regional(b, g, i, v);
                    b.muscle.preset == Some((g, i)) && b.muscle.view == v
                });
            }
        }
    }
    for (i, &(group, name, _, _)) in MOTIONS.iter().enumerate() {
        for (label, progress) in [("start", 0.), ("mid", 0.5), ("end", 1.)] {
            cases.add(
                "movements",
                format!("{} / {name} / {label}", GROUPS[group]),
                move |b| {
                    b.load_system(1);
                    b.subsection = 1;
                    movement(b, i);
                    b.muscle.playing = false;
                    b.muscle.progress = progress;
                    b.muscle.motion == Some(i)
                },
            );
        }
    }
}

pub(super) fn tree(b: &Body) -> El {
    let mut choices = row()
        .w_full()
        .flex_wrap()
        .gap(5.)
        .child(tree::node(
            "Overview",
            b.muscle.scene.is_none() && b.muscle.motion.is_none(),
            false,
            |s| {
                reset(&mut s.body);
                s.body.load_system(1)
            },
        ))
        .child(tree::group(
            "Movements",
            GROUPS.len(),
            b.subsection == 1,
            2,
            |s| {
                let b = &mut s.body;
                b.subsection = if b.subsection == 1 { 0 } else { 1 };
            },
        ))
        .child(tree::node(
            "Attachments",
            b.muscle.scene == Some("Attachments"),
            false,
            |s| {
                let b = &mut s.body;
                reset(b);
                b.subsection = 2;
                b.muscle.scene = Some("Attachments");
                b.region(7);
                b.pivot[1] = 0.5;
                b.half = 0.65;
                b.only = Some(
                    catalog()
                        .parts
                        .iter()
                        .enumerate()
                        .filter_map(|(i, p)| {
                            (p.detailed() && matches!(p.layer, 0 | 14)).then_some(i)
                        })
                        .collect(),
                );
            },
        ));
    for (i, (name, _)) in REGIONAL.iter().enumerate() {
        choices = choices.child(tree::group(
            name,
            REGIONAL[i].1.len(),
            b.subsection == i + 3,
            2,
            move |s| {
                let b = &mut s.body;
                b.subsection = if b.subsection == i + 3 { 0 } else { i + 3 };
                b.muscle.branch = None;
            },
        ));
    }
    let mut branch = col()
        .w_full()
        .gap(7.)
        .child(tree::level(2, "Muscles", choices));
    let mut sub = row().w_full().gap(5.).flex_wrap();
    let mut nested = row().w_full().gap(4.).flex_wrap();
    let mut heading = None;
    let mut nested_title = None;
    if b.subsection == 1 {
        heading = Some("Movements");
        for (i, name) in GROUPS.iter().enumerate() {
            sub = sub.child(destination(
                *name,
                b.muscle.motion.is_some_and(|j| MOTIONS[j].0 == i),
                move |s| {
                    movement(&mut s.body, MOTIONS.iter().position(|m| m.0 == i).unwrap());
                },
            ));
        }
    } else if b.subsection == 2 {
        heading = Some("Attachments");
        sub = sub.child(para(
            "Red · origin    Blue · insertion\nSelect a footprint on the bone.",
            10.5,
            TEXT,
        ));
    } else if (3..3 + REGIONAL.len()).contains(&b.subsection) {
        let g = b.subsection - 3;
        heading = Some(REGIONAL[g].0);
        for (i, (name, _)) in REGIONAL[g].1.iter().enumerate() {
            if let Some((first, title)) = disclosure(g, i) {
                let open = b.muscle.branch == Some((g, first));
                if i == first {
                    sub = sub.child(tree::group(title, 0, open, 3, move |s| {
                        s.body.muscle.branch = (!open).then_some((g, first))
                    }));
                }
                if !open {
                    continue;
                }
                nested_title = Some(title);
                nested = nested.child(destination(
                    name,
                    b.muscle.preset == Some((g, i)),
                    move |s| regional(&mut s.body, g, i, 0),
                ));
                continue;
            }
            sub = sub.child(destination(
                name,
                b.muscle.preset == Some((g, i)),
                move |s| {
                    s.body.muscle.branch = None;
                    regional(&mut s.body, g, i, 0);
                },
            ));
        }
    }
    if let Some(title) = heading {
        branch = branch.child(tree::level(3, title, sub));
    }
    if let Some(title) = nested_title {
        branch = branch.child(tree::level(4, title, nested));
    }
    if let Some((g, i)) = b.muscle.preset.filter(|&(g, i)| {
        b.subsection == g + 3 && disclosure(g, i).map(|(first, _)| (g, first)) == b.muscle.branch
    }) {
        let name = REGIONAL[g].1[i].0;
        let mut controls = row().w_full().gap(5.).flex_wrap();
        for (v, title) in views(name).iter().enumerate() {
            controls = controls.child(destination(title, b.muscle.view == v, move |s| {
                regional(&mut s.body, g, i, v)
            }));
        }
        if !labels::targets(name, b.muscle.view).is_empty() {
            controls = controls.child(destination("Labels", b.muscle.labels, |s| {
                s.body.muscle.labels = !s.body.muscle.labels
            }));
        }
        branch = branch.child(tree::level(
            if disclosure(g, i).is_some() { 5 } else { 4 },
            name,
            controls,
        ));
    }
    branch
}
