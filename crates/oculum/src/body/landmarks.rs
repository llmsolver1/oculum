//! Surface annotations for the packed skeletal meshes.
use super::*;

// Model-space tenths of a millimetre and sampled surface visibility.
type Anchor = (&'static str, [i16; 3], u128);

const STEP: f32 = std::f32::consts::FRAC_PI_8;

fn sightline([yaw, pitch]: [f32; 2]) -> usize {
    let row = (pitch / STEP).round() as i32;
    match row {
        ..=-4 => 112,
        4.. => 113,
        _ => ((row + 3) * 16 + ((yaw / STEP).round() as i32).rem_euclid(16)) as usize,
    }
}

fn direction([yaw, pitch]: [f32; 2]) -> [f32; 3] {
    [
        yaw.sin() * pitch.cos(),
        pitch.sin(),
        yaw.cos() * pitch.cos(),
    ]
}

// Favor the middle of a visible patch rather than a grazing view of its edge.
fn reveal(mask: u128, angles: [f32; 2]) -> [f32; 2] {
    if mask & (1 << sightline(angles)) != 0 {
        return angles;
    }
    let views = (0..114)
        .filter(|bit| mask & (1 << bit) != 0)
        .map(|bit| match bit {
            112 => [angles[0], -4. * STEP],
            113 => [angles[0], 4. * STEP],
            _ => [(bit % 16) as f32 * STEP, (bit / 16 - 3) as f32 * STEP],
        });
    let mut center = direction(angles);
    for view in views.clone() {
        let d = direction(view);
        for j in 0..3 {
            center[j] += d[j] * view[1].cos().max(0.2);
        }
    }
    let score = |a| {
        direction(a)
            .iter()
            .zip(center)
            .map(|(x, y)| x * y)
            .sum::<f32>()
    };
    views
        .max_by(|a, b| score(*a).total_cmp(&score(*b)))
        .unwrap_or(angles)
}

#[derive(Clone, Copy, Default)]
pub(super) struct Labels {
    bone: Option<usize>,
    expanded: bool,
    selected: Option<usize>,
    hidden: u32,
}

fn data(i: usize) -> &'static [Anchor] {
    anchors(&catalog().parts[i].id)
}

pub(super) fn available(i: usize) -> bool {
    !data(i).is_empty()
}

fn state(b: &Body, i: usize) -> Labels {
    if b.labels.bone == Some(i) {
        b.labels
    } else {
        Labels {
            bone: Some(i),
            ..Labels::default()
        }
    }
}

// controls() has no layout argument: use the logical stage of the last frame.
fn compact(b: &Body) -> bool {
    b.stage[0] > 0. && b.stage[0] <= 870.
}

fn show(b: &mut Body, i: usize) {
    b.labels = state(b, i);
    if !b.landmarks || b.only.as_deref() != Some(&[i]) {
        b.inspect(vec![i]);
        if compact(b) {
            let [w, h] = b.stage;
            b.half *= (h / w.max(1.) * 0.8).max(1.);
        } else {
            b.pan[0] = if b.left && b.stage[0] > 1024. {
                -0.09
            } else {
                -0.28
            };
        }
        let name = &catalog().parts[i].name;
        // An oblique superior view separates the paired processes and opens
        // the canal, even when arriving from a lateral view of the column.
        b.angles =
            if name.starts_with("Vertebra ") || name.ends_with("(C1)") || name.ends_with("(C2)") {
                [2.72, 0.88]
            } else if name.ends_with("sesamoid bones of foot") {
                [0., -1.18]
            } else if name.ends_with("of foot") || name.ends_with("metatarsal bone") {
                [0., 1.18]
            } else {
                [0., 0.]
            };
        let visible = |bit: usize| data(i).iter().filter(|p| p.2 & (1 << bit) != 0).count();
        if visible(sightline(b.angles)) == 0 {
            // A few slender bones present only their unmarked face anteriorly.
            let best = (0..114).max_by_key(|&bit| visible(bit)).unwrap();
            b.angles = reveal(1 << best, b.angles);
        }
    }
    b.landmarks = true;
}

fn select(b: &mut Body, i: usize, n: usize) {
    show(b, i);
    b.labels.hidden &= !(1 << n);
    let mask = data(i)[n].2;
    let in_view = mask & (1 << sightline(b.angles)) != 0;
    b.labels.selected = (b.labels.selected != Some(n) || !in_view).then_some(n);
    if b.labels.selected.is_some() {
        b.angles = reveal(mask, b.angles);
        b.phone = phone::Sheet::None;
    }
}

fn ink(b: &Body, n: usize) -> Color {
    if b.colored {
        [GOLD, BLUE, GREEN, PURPLE, RED][n % 5]
    } else {
        GOLD
    }
}

pub(super) fn controls(b: &Body, i: usize) -> El {
    let points = data(i);
    let labels = state(b, i);
    let all = (1u32 << points.len()) - 1;
    let count = points.len() - labels.hidden.count_ones() as usize;
    let mut block = col()
        .w_full()
        .gap(6.)
        .child(
            button(
                if b.landmarks {
                    format!("Hide landmarks   {count}")
                } else {
                    format!("Show landmarks   {}", points.len())
                },
                b.landmarks,
                move |s| {
                    let b = &mut s.body;
                    if b.landmarks {
                        b.landmarks = false;
                    } else {
                        show(b, i);
                        b.labels.hidden = 0;
                    }
                },
            )
            .w_full()
            .h(38.)
            .radius(10.)
            .border(1., GOLD.alpha(0.65)),
        )
        .child(
            button("Landmarks in colour", b.colored && b.landmarks, move |s| {
                let b = &mut s.body;
                b.colored = !b.landmarks || !b.colored;
                show(b, i);
            })
            .w_full()
            .h(36.)
            .radius(18.)
            .border(1., GOLD.alpha(0.65)),
        );

    if let Some(n) = labels.selected.filter(|_| b.landmarks) {
        let solo = labels.hidden == (all ^ (1 << n));
        block = block.child(
            row()
                .w_full()
                .center_y()
                .gap(5.)
                .child(txt(points[n].0, 11., 650., ink(b, n)).grow(1.).wrap())
                .child(button(
                    if solo { "Show all" } else { "Only this" },
                    solo,
                    move |s| {
                        let b = &mut s.body;
                        b.labels.hidden = if solo { 0 } else { all ^ (1 << n) };
                        if !solo {
                            b.angles = reveal(data(i)[n].2, b.angles);
                            b.phone = phone::Sheet::None;
                        }
                    },
                ))
                .child(
                    button("×", false, |s| s.body.labels.selected = None)
                        .label("Clear landmark selection"),
                ),
        );
    }
    block = block.child(
        row()
            .w_full()
            .h(32.)
            .center_y()
            .justify_between()
            .role("button")
            .focusable(true)
            .hover_fill(CARD)
            .child(eyebrow(format!("LANDMARKS   {}", points.len())))
            .child(txt(
                if labels.expanded { "−" } else { "+" },
                16.,
                550.,
                PANEL_TEXT,
            ))
            .on_press(move |s: &mut AppState| {
                s.body.labels = state(&s.body, i);
                s.body.labels.expanded = !s.body.labels.expanded;
            }),
    );
    if !labels.expanded {
        return block;
    }
    if labels.hidden != 0 || !b.landmarks {
        block = block.child(
            button("Show all", false, move |s| {
                show(&mut s.body, i);
                s.body.labels.hidden = 0;
            })
            .w_full(),
        );
    }
    for (n, &(name, _, _)) in points.iter().enumerate() {
        let visible = b.landmarks && labels.hidden & (1 << n) == 0;
        let active = visible && labels.selected == Some(n);
        let color = if visible { ink(b, n) } else { DIM };
        block = block.child(
            row()
                .w_full()
                .center_y()
                .gap(4.)
                .child(
                    row()
                        .h(if compact(b) { 42. } else { 32. })
                        .grow(1.)
                        .center_y()
                        .px(5.)
                        .gap(7.)
                        .radius(6.)
                        .fill(if active { GOLD_BG } else { PANEL })
                        .hover_fill(CARD_HI)
                        .role("button")
                        .focusable(true)
                        .child(
                            el().size(8., 8.)
                                .radius(4.)
                                .border(1., color)
                                .fill(if visible { color } else { PANEL }),
                        )
                        .child(
                            txt(name, 10.5, 550., if active { color } else { PANEL_TEXT }).wrap(),
                        )
                        .on_press(move |s: &mut AppState| select(&mut s.body, i, n)),
                )
                .child(
                    button(if visible { "Hide" } else { "Show" }, false, move |s| {
                        let b = &mut s.body;
                        if !b.landmarks {
                            show(b, i);
                            b.labels.hidden = all;
                        }
                        b.labels.hidden ^= 1 << n;
                        if b.labels.hidden & (1 << n) == 0 {
                            b.angles = reveal(data(i)[n].2, b.angles);
                        }
                        if b.labels.selected == Some(n) {
                            b.labels.selected = None;
                        }
                        if b.labels.hidden == all {
                            b.landmarks = false;
                            b.labels.hidden = 0;
                        }
                    })
                    .label(format!("{} {name}", if visible { "Hide" } else { "Show" })),
                ),
        );
    }
    block
}

// Reserve vertical slots for the captions. Skip slots directly over markers
// (e.g. the tips of the transverse processes in a superior lumbar view).
fn slots(side: &[(usize, f32, f32)], end: f32, right: bool, height: f32) -> Vec<f32> {
    let top = 140.;
    let bottom = (height - 86.).max(top);
    let mut slots = Vec::new();
    for gap in [32., 26., 23.] {
        slots.clear();
        let mut y = top;
        while y <= bottom {
            if !side.iter().any(|&(_, px, py)| {
                let overlaps = if right {
                    px > end - 10.
                } else {
                    px < end + 10.
                };
                overlaps && (py - y).abs() < 22.
            }) {
                slots.push(y);
            }
            y += gap;
        }
        if slots.len() >= side.len() {
            break;
        }
    }
    slots
}

pub(super) fn overlay(b: &Body, w: f32, h: f32) -> El {
    let Some(i) = b.selected else { return el() };
    if !b.landmarks
        || b.plane != 0
        || b.flight.is_some()
        || b.compare_mode
        || b.listing
        || b.resources
    {
        return el();
    }
    let labels = state(b, i);
    let points = data(i);
    let mobile = w < 860.;
    let left = if b.left && w >= 980. { 296. } else { 14. };
    let right = w - if mobile {
        14.
    } else if w < 980. {
        288.
    } else if w < 1320. {
        346.
    } else {
        418.
    };
    let view = 1u128 << sightline(b.angles);
    let (sy, cy) = b.angles[0].sin_cos();
    let (sp, cp) = b.angles[1].sin_cos();
    let scale = h * 0.5 / b.half;
    let mut marks = vec![];
    for (n, &(_, xyz, mask)) in points.iter().enumerate() {
        if labels.hidden & (1 << n) != 0 || mask & view == 0 {
            continue;
        }
        // Match rotate() and the orthographic projection in model.wgsl.
        let [dx, dy, dz] = [0, 1, 2].map(|j| xyz[j] as f32 * 0.0001 - b.pivot[j]);
        let x = w * 0.5 * (1. + b.pan[0]) + scale * (dx * cy - dz * sy);
        let y = h * 0.5 * (1. - b.pan[1]) - scale * (dy * cp - (dx * sy + dz * cy) * sp);
        let bottom = if mobile { h - 116. } else { h - 40. };
        if x > left && x < right && y > 68. && y < bottom {
            marks.push((n, x, y));
        }
    }
    let width = ((right - left) * 0.27).clamp(100., 168.);
    let mut layer = el().absolute(0., 0.).size(w, h);
    let mut lines = rune::Shape::new();
    // Keep the selected target above adjacent markers on small joint surfaces.
    let mut selected = None;
    if mobile {
        let caption = match labels.selected {
            Some(n) if marks.iter().any(|m| m.0 == n) => points[n].0,
            Some(_) => "Selected landmark out of view",
            None if marks.is_empty() => "Rotate to see landmarks",
            None => "Tap a marker to identify it",
        };
        layer = layer.child(
            row()
                .absolute(left, h - 154.)
                .size((right - left).max(0.), 32.)
                .center()
                .child(
                    txt(caption, 12., 650., TEXT)
                        .padding(6.)
                        .radius(6.)
                        .fill(PANEL),
                ),
        );
    }
    // Split around the median projected x so a lateral orbit cannot send
    // every label into one column. Keep each side in vertical anchor order.
    marks.sort_by(|a, b| a.1.total_cmp(&b.1));
    let split = if marks.len() == 1 && marks[0].1 < (left + right) * 0.5 {
        1
    } else {
        marks.len() / 2
    };
    let (lhs, rhs) = marks.split_at_mut(split);
    for (right_side, side) in [(false, lhs), (true, rhs)] {
        side.sort_by(|a, b| a.2.total_cmp(&b.2));
        let end = if right_side {
            right - width
        } else {
            left + width
        };
        let rows = slots(side, end, right_side, h);
        let mut next = 0;
        for (j, &(n, x, y)) in side.iter().enumerate() {
            let active = labels.selected == Some(n);
            let dim = labels.selected.is_some() && !active;
            let color = ink(b, n);
            let name = points[n].0;
            let diameter = if active {
                16.
            } else if mobile {
                13.
            } else {
                11.
            };
            let radius = if mobile { 17. } else { 10. };
            let marker = el()
                .absolute(x - radius, y - radius)
                .size(2. * radius, 2. * radius)
                .center()
                .role("button")
                .label(name)
                .radius(radius)
                .hover_fill(TEXT.alpha(0.35))
                .child(
                    el().size(diameter, diameter)
                        .radius(diameter / 2.)
                        .border(2., PANEL)
                        .fill(if dim { color.alpha(0.55) } else { color }),
                )
                .on_press(move |s: &mut AppState| select(&mut s.body, i, n));
            if active {
                selected = Some(marker);
            } else {
                layer = layer.child(marker);
            }
            if mobile {
                if active {
                    lines = lines.line(
                        [x, y],
                        [w * 0.5, h - 138.],
                        1.5,
                        rune::LineCap::Round,
                        color,
                    );
                }
                continue;
            }
            if rows.len() < side.len() && !active {
                continue;
            }
            let last = if rows.len() < side.len() {
                rows.len().saturating_sub(1)
            } else {
                rows.len() - (side.len() - j)
            };
            while next < last && (rows[next + 1] - y).abs() < (rows[next] - y).abs() {
                next += 1;
            }
            let ty = rows.get(next).copied().unwrap_or(y);
            next += 1;
            let caption = if name.len() as f32 * 6.1 > width - 10. {
                name.replace("Superior ", "Sup. ")
                    .replace("Inferior ", "Inf. ")
                    .replace("Anterior ", "Ant. ")
                    .replace("Posterior ", "Post. ")
                    .replace("articular process", "art. proc.")
                    .replace("Transverse", "Transv.")
            } else {
                name.to_owned()
            };
            lines = lines.line(
                [x, y],
                [end, ty],
                if active { 2. } else { 1. },
                rune::LineCap::Round,
                if active {
                    color
                } else {
                    PANEL_TEXT.alpha(if dim { 0.25 } else { 0.7 })
                },
            );
            let label = row()
                .absolute(if right_side { end } else { left }, ty - 11.)
                .size(width, 22.)
                .center_y()
                .px(5.)
                .radius(6.)
                .fill(if active { GOLD_BG } else { PANEL.alpha(0.88) })
                .hover_fill(CARD_HI)
                .role("button")
                .focusable(true)
                .label(name)
                .on_press(move |s: &mut AppState| select(&mut s.body, i, n));
            let label = if right_side {
                label
            } else {
                label.justify_end()
            };
            layer = layer.child(label.child(txt(
                caption,
                if width < 135. { 9. } else { 10.5 },
                600.,
                if dim {
                    DIM
                } else if b.colored || active {
                    color
                } else {
                    TEXT
                },
            )));
        }
    }
    if let Some(marker) = selected {
        layer = layer.child(marker);
    }
    el().absolute(0., 0.)
        .size(w, h)
        .child(rune::canvas(lines).absolute(0., 0.).size(w, h))
        .child(layer)
}

include!("landmarks/anchors.rs");
