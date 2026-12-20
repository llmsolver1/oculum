//! Study plates share the atlas camera, geometry and depth-tested picking buffer.
use super::*;

struct Plate {
    region: &'static str,
    title: &'static str,
    system: usize,
    yaw: f32,
    names: &'static [&'static str],
}

const fn plate(
    region: &'static str,
    title: &'static str,
    system: usize,
    yaw: f32,
    names: &'static [&'static str],
) -> Plate {
    Plate {
        region,
        title,
        system,
        yaw,
        names,
    }
}

const PLATES: &[Plate] = &[
    plate(
        "Head & neck",
        "Facial skeleton",
        0,
        0.65,
        &[
            "Frontal bone",
            "Left parietal bone",
            "Left temporal bone",
            "Left nasal bone",
            "Left zygomatic bone",
            "Left maxilla",
            "Mandible",
        ],
    ),
    plate(
        "Head & neck",
        "Muscles of chewing",
        1,
        1.3,
        &[
            "Left temporalis muscle",
            "Left superficial part of masseter",
            "Left zygomatic bone",
            "Mandible",
        ],
    ),
    plate(
        "Head & neck",
        "Left brainstem",
        3,
        1.35,
        &[
            "Left thalamus",
            "Left midbrain",
            "Left pons",
            "Left medulla oblongata",
        ],
    ),
    plate(
        "Thorax",
        "Heart & outflow",
        2,
        0.,
        &[
            "Right atrium",
            "Right ventricle",
            "Left atrium",
            "Left ventricle",
            "Ascending aorta",
            "Pulmonary trunk",
        ],
    ),
    plate(
        "Thorax",
        "Aortic arch",
        2,
        0.,
        &[
            "Ascending aorta",
            "Aortic arch",
            "Brachiocephalic trunk",
            "Left common carotid artery",
            "Left subclavian artery",
        ],
    ),
    plate(
        "Thorax",
        "Lung lobes",
        5,
        -0.5,
        &[
            "Trachea",
            "Superior lobe of right lung",
            "Middle lobe of right lung",
            "Inferior lobe of right lung",
            "Superior lobe of left lung",
            "Inferior lobe of left lung",
        ],
    ),
    plate(
        "Thorax",
        "Airway branches",
        5,
        0.,
        &["Trachea", "Left main bronchus", "Right main bronchus"],
    ),
    plate(
        "Abdomen & pelvis",
        "Upper digestion",
        6,
        0.,
        &["Stomach", "Duodenum", "Pancreas", "Spleen"],
    ),
    plate(
        "Abdomen & pelvis",
        "Large intestine",
        6,
        0.,
        &[
            "Caecum",
            "Ascending colon",
            "Transverse colon",
            "Descending colon",
            "Sigmoid colon",
            "Rectum",
        ],
    ),
    plate(
        "Abdomen & pelvis",
        "Urinary tract",
        7,
        0.,
        &[
            "Right kidney",
            "Left kidney",
            "Right ureter",
            "Left ureter",
            "Urinary bladder",
        ],
    ),
    plate(
        "Abdomen & pelvis",
        "Pelvic ring",
        0,
        0.,
        &["Sacrum", "Coccyx", "Right hip bone", "Left hip bone"],
    ),
    plate(
        "Upper limb",
        "Left arm bones",
        0,
        0.,
        &[
            "Left clavicle",
            "Left scapula",
            "Left humerus",
            "Left radius",
            "Left ulna",
        ],
    ),
    plate(
        "Upper limb",
        "Left arm arteries",
        2,
        0.,
        &[
            "Left axillary artery",
            "Left brachial artery",
            "Left radial artery",
            "Left ulnar artery",
        ],
    ),
    plate(
        "Upper limb",
        "Left arm nerves",
        4,
        0.,
        &["Left median nerve", "Left radial nerve", "Left ulnar nerve"],
    ),
    plate(
        "Lower limb",
        "Left leg bones",
        0,
        0.,
        &["Left femur", "Left patella", "Left tibia", "Left fibula"],
    ),
    plate(
        "Lower limb",
        "Anterior thigh",
        1,
        0.,
        &[
            "Left sartorius muscle",
            "Left rectus femoris muscle",
            "Left vastus medialis muscle",
            "Left vastus lateralis muscle",
        ],
    ),
    plate(
        "Lower limb",
        "Left foot",
        0,
        1.15,
        &[
            "Left talus",
            "Left calcaneus",
            "Left navicular bone",
            "Left cuboid bone",
            "Left first metatarsal bone",
            "Left fifth metatarsal bone",
        ],
    ),
];

#[derive(Default)]
pub(super) struct Plates {
    pub active: bool,
    index: usize,
    menu: bool,
    hidden: bool,
    test: Option<Test>,
}

#[derive(Default)]
struct Test {
    order: Vec<usize>,
    step: usize,
    score: usize,
    answer: Option<usize>,
}

pub(super) fn open(s: &mut AppState) {
    show_body(s);
    let b = &mut s.body;
    let index = PLATES
        .iter()
        .position(|p| p.system == b.system)
        .unwrap_or(0);
    let [w, h] = b.stage;
    load(b, index, w, h);
}

fn load(b: &mut Body, index: usize, w: f32, h: f32) {
    let p = &PLATES[index];
    let ids: Vec<_> = p
        .names
        .iter()
        .filter_map(|&name| {
            catalog()
                .parts
                .iter()
                .position(|part| part.primary() && part.name == name)
        })
        .collect();
    b.load_system(p.system);
    b.plane = 0;
    b.style = 0;
    b.scenes = false;
    b.isolate(ids);
    b.plates = Plates {
        active: true,
        index,
        ..Default::default()
    };
    fit(b, w, h);
}

#[cfg(all(feature = "review", target_arch = "wasm32"))]
pub(super) fn review(cases: &mut review::Cases) {
    for (i, p) in PLATES.iter().enumerate() {
        cases.add("plates", format!("{} / {}", p.region, p.title), move |b| {
            let [w, h] = b.stage;
            load(b, i, w, h);
            b.tree.original.len() == p.names.len()
        });
    }
}

fn panel_size(w: f32, h: f32) -> (f32, f32) {
    if w < 850. {
        ((w - 20.).max(1.), (h * 0.25).clamp(112., 180.))
    } else {
        (260., (h - 82.).clamp(60., 440.))
    }
}

fn fit(b: &mut Body, w: f32, h: f32) {
    let ids = b.visible();
    if ids.is_empty() {
        return;
    }
    b.focus(&ids);
    b.flight = None;
    b.angles = [PLATES[b.plates.index].yaw, 0.];
    let (sin, cos) = b.angles[0].sin_cos();
    let mut width = 0_f32;
    let mut height = 0_f32;
    for i in ids {
        let [lo, hi] = catalog().parts[i].bounds;
        height = height.max(hi[1] - b.pivot[1]).max(b.pivot[1] - lo[1]);
        for x in [lo[0], hi[0]] {
            for z in [lo[2], hi[2]] {
                width = width.max(((x - b.pivot[0]) * cos - (z - b.pivot[2]) * sin).abs());
            }
        }
    }
    if w > 0. && h > 0. {
        let (pw, ph) = panel_size(w, h);
        let (right, bottom) = if w < 850. {
            (0., ph + 10.)
        } else {
            (pw + 10., 0.)
        };
        b.pan = [-right / w, (bottom - 56.) / h];
        b.half = (width / (w - right - 32.).max(64.)).max(height / (h - bottom - 88.).max(64.))
            * h
            * 1.08;
    }
}

fn exit(s: &mut AppState) {
    let b = &mut s.body;
    b.plates = Plates::default();
    b.load_system(b.system);
}

fn choose(b: &mut Body, n: usize) {
    let Some(ids) = b.only.as_deref() else { return };
    let Some(&id) = ids.get(n) else {
        return;
    };
    if let Some(test) = &mut b.plates.test {
        let Some(&target) = test.order.get(test.step) else {
            return;
        };
        if test.answer.is_some() {
            return;
        }
        test.answer = Some(n);
        test.score += usize::from(n == target);
        b.selected = ids.get(target).copied();
    } else {
        b.selected = (b.selected != Some(id)).then_some(id);
    }
}

type Point = [f32; 2];
fn distance(a: Point, b: Point) -> f32 {
    (a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)
}

// Use the projected centre of the *visible* fragment cloud, then snap back to
// a real fragment. This also handles curved bones, thin vessels and stale poses
// while the next GPU frame is in flight.
fn markers(b: &Body, ids: &[usize], w: f32, h: f32, right: f32, bottom: f32) -> Vec<Option<Point>> {
    let mut marks = vec![None; ids.len()];
    let [nx, ny] = b.size.map(|v| v as usize);
    if nx == 0 || ny == 0 || b.ids.len() != nx * ny * 4 {
        return marks;
    }
    let mut slots = vec![None; catalog().parts.len() + 1];
    for (n, &id) in ids.iter().enumerate() {
        slots[id + 1] = Some(n);
    }
    let mut points = vec![Vec::new(); ids.len()];
    let mut sums = vec![[0., 0.]; ids.len()];
    let sx = w / nx as f32;
    let sy = h / ny as f32;
    let stride_x = (3. / sx).round().max(1.) as usize;
    let stride_y = (3. / sy).round().max(1.) as usize;
    for y in (0..ny).step_by(stride_y) {
        let py = (y as f32 + 0.5) * sy;
        if py < 72. || py > bottom - 16. {
            continue;
        }
        for x in (0..nx).step_by(stride_x) {
            let px = (x as f32 + 0.5) * sx;
            if px < 16. || px > right - 16. {
                continue;
            }
            let pos = 4 * (y * nx + x);
            let id = u32::from_le_bytes(b.ids[pos..pos + 4].try_into().unwrap()) as usize;
            if let Some(&Some(n)) = slots.get(id) {
                points[n].push([px, py]);
                sums[n][0] += px;
                sums[n][1] += py;
            }
        }
    }
    // Reserve room for small structures first.
    let mut order: Vec<_> = (0..ids.len()).collect();
    order.sort_by_key(|&n| points[n].len());
    for n in order {
        let cloud = &points[n];
        if cloud.is_empty() {
            continue;
        }
        let centre = sums[n].map(|v| v / cloud.len() as f32);
        marks[n] = cloud
            .iter()
            .copied()
            .filter(|&p| marks.iter().flatten().all(|&q| distance(p, q) >= 32. * 32.))
            .min_by(|&a, &b| distance(a, centre).total_cmp(&distance(b, centre)));
    }
    marks
}

fn menu(w: f32, h: f32, current: usize) -> El {
    let width = (w - 20.).min(348.);
    let mut list = col().w_full().gap(5.);
    let mut region = "";
    for (index, p) in PLATES.iter().enumerate() {
        if region != p.region {
            region = p.region;
            list = list.child(eyebrow(region.to_uppercase()).padding(6.));
        }
        list = list.child(
            row()
                .w_full()
                .h(40.)
                .center_y()
                .gap(9.)
                .px(10.)
                .radius(9.)
                .fill(if index == current { GOLD_BG } else { CARD })
                .hover_fill(CARD_HI)
                .role("button")
                .focusable(true)
                .label(p.title)
                .child(txt(format!("{:02}", index + 1), 10., 650., GOLD))
                .child(flex_para(p.title, 11.5, TEXT))
                .child(txt(SYSTEMS[p.system].0, 9., 500., MUTED))
                .on_press(move |s: &mut AppState| load(&mut s.body, index, w, h)),
        );
    }
    sheet(10., 58., width, (h - 68.).max(60.), list)
}

fn badge(n: usize, active: bool) -> El {
    el().size(26., 26.)
        .radius(13.)
        .center()
        .border(1.5, GOLD)
        .fill(if active { GOLD } else { BG })
        .child(txt(
            (n + 1).to_string(),
            11.,
            700.,
            if active { BG } else { TEXT },
        ))
}

fn study(b: &Body, ids: &[usize], marks: &[Option<Point>], compact: bool) -> El {
    let mut list = col().w_full().gap(4.);
    for (n, &id) in ids.iter().enumerate() {
        let active = b.selected == Some(id);
        let name = if b.plates.hidden && !active {
            "Reveal"
        } else {
            &catalog().parts[id].name
        };
        let color = if active {
            GOLD
        } else if marks[n].is_some() {
            TEXT
        } else {
            DIM
        };
        list = list.child(
            row()
                .w_full()
                .center_y()
                .gap(8.)
                .px(5.)
                .h(if compact { 34. } else { 40. })
                .radius(9.)
                .fill(if active { GOLD_BG } else { CARD })
                .hover_fill(CARD_HI)
                .role("button")
                .focusable(true)
                .label(format!("{} · {name}", n + 1))
                .child(badge(n, active))
                .child(flex_para(name, 11., color))
                .on_press(move |s: &mut AppState| choose(&mut s.body, n)),
        );
    }
    list
}

fn quiz_panel(test: &Test, ids: &[usize], marks: &[Option<Point>]) -> El {
    let mut panel = col().w_full().gap(5.);
    let Some(&target) = test.order.get(test.step) else {
        return panel
            .child(section_title(format!(
                "Result   {} / {}",
                test.score,
                test.order.len()
            )))
            .child(lead("Return to the labels to review this plate."));
    };
    let name = &catalog().parts[ids[target]].name;
    panel = panel
        .child(eyebrow(format!(
            "FIND   {} / {}",
            test.step + 1,
            test.order.len()
        )))
        .child(para(name, 12., TEXT));
    if let Some(answer) = test.answer {
        panel = panel
            .child(if answer == target {
                note(format!("Correct · {}", target + 1), GREEN)
            } else {
                note(
                    format!("You chose {}. Answer: {}", answer + 1, target + 1),
                    GOLD,
                )
            })
            .child(chip(
                if test.step + 1 == test.order.len() {
                    "Results"
                } else {
                    "Next"
                },
                true,
                |s| {
                    if let Some(test) = &mut s.body.plates.test {
                        test.answer = None;
                        test.step += 1;
                        s.body.selected = None;
                    }
                },
            ));
    } else if marks[target].is_none() {
        panel = panel.child(note("Rotate to expose the structure.", GOLD));
    } else {
        panel = panel.child(note("Tap its number on the model.", MUTED));
    }
    panel
}

pub(super) fn overlay(s: &AppState, w: f32, h: f32) -> El {
    let b = &s.body;
    let p = &b.plates;
    let ids = b.only.as_deref().unwrap_or_default();
    let compact = w < 850.;
    let (width, height) = panel_size(w, h);
    let x = w - width - 10.;
    let y = if compact { h - height - 10. } else { 68. };
    let marks = markers(
        b,
        ids,
        w,
        h,
        if compact { w } else { x },
        if compact { y } else { h },
    );
    let stage = el()
        .absolute(0., 0.)
        .size(w, h)
        .on_wheel(move |s: &mut AppState, e: WheelEvent, tx: &mut Tx| {
            if e.touch {
                s.body.pan_by(e.dx, e.dy, w, h);
            } else {
                let delta = e.ticks.filter(|v| v.abs() > 0.001).unwrap_or(e.dy * 0.012);
                s.body.half = (s.body.half * (-0.15 * delta).exp()).clamp(0.002, 3.);
            }
            tx.instant();
            true
        })
        .on_magnify(move |s: &mut AppState, e: rune::MagnifyEvent, tx: &mut Tx| {
            s.body.zoom_at(1. + e.delta, e.x, e.y, w, h);
            tx.instant();
            true
        })
        .on_drag(|s: &mut AppState, d: &mut Drag, tx: &mut Tx| {
            let b = &mut s.body;
            match d.phase {
                Phase::Down => {
                    b.interrupt();
                    b.start = b.angles;
                }
                Phase::Move => {
                    if d.dx.abs() + d.dy.abs() > 3. {
                        b.dragging = true;
                        b.angles = [
                            b.start[0] - d.dx * 0.008,
                            (b.start[1] + d.dy * 0.008).clamp(-1.57, 1.57),
                        ];
                    }
                }
                Phase::Up => {
                    if !b.dragging && !d.cancelled() {
                        if let Some(n) = b
                            .hit(d.x, d.y, d.w, d.h)
                            .and_then(|i| b.only.as_ref()?.iter().position(|&id| id == i))
                        {
                            choose(b, n);
                        }
                    }
                    b.dragging = false;
                }
            }
            tx.instant();
        });
    let header = row()
        .absolute(10., 10.)
        .w(w - 20.)
        .center_y()
        .gap(6.)
        .child(chip(if p.menu { "Close" } else { "Plates" }, p.menu, |s| {
            s.body.plates.menu = !s.body.plates.menu
        }))
        .child(flex_para(
            format!("{:02}   {}", p.index + 1, PLATES[p.index].title),
            11.,
            TEXT,
        ))
        .child(chip("Fit", false, move |s| fit(&mut s.body, w, h)))
        .child(chip("Exit", false, exit));
    let mut layer = el().absolute(0., 0.).size(w, h).child(stage).child(header);
    if p.menu {
        return layer.child(menu(w, h, p.index));
    }
    if ids.len() != PLATES[p.index].names.len() {
        let index = p.index;
        return layer.child(
            chip("Restore plate", true, move |s| {
                load(&mut s.body, index, w, h)
            })
            .absolute(10., 68.),
        );
    }
    for (n, mark) in marks.iter().enumerate() {
        if let Some([px, py]) = mark {
            layer = layer.child(
                el().absolute(px - 16., py - 16.)
                    .size(32., 32.)
                    .center()
                    .role("button")
                    .focusable(true)
                    .label(format!("Marker {}", n + 1))
                    .child(badge(n, b.selected == Some(ids[n])))
                    .on_press(move |s: &mut AppState| choose(&mut s.body, n)),
            );
        }
    }
    let mut controls = row().w_full().center_y().gap(6.);
    let contents = if let Some(test) = &p.test {
        controls = controls.child(chip("End test", false, |s| {
            s.body.plates.test = None;
            s.body.selected = None;
        }));
        quiz_panel(test, ids, &marks)
    } else {
        controls = controls.child(chip(
            if p.hidden {
                "Show labels"
            } else {
                "Hide labels"
            },
            p.hidden,
            |s| {
                s.body.plates.hidden = !s.body.plates.hidden;
                s.body.selected = None;
            },
        ));
        let mut order: Vec<_> = marks
            .iter()
            .enumerate()
            .filter_map(|(n, m)| m.map(|_| n))
            .collect();
        if order.len() >= 2 {
            order.sort_by_key(|&n| (n * 5 + 3) % 11);
            controls = controls.child(chip("Self-test", true, move |s| {
                s.body.selected = None;
                s.body.plates.test = Some(Test {
                    order: order.clone(),
                    ..Default::default()
                });
            }));
        }
        study(b, ids, &marks, compact)
    };
    let hint = if let Some(err) = &b.error {
        note(err.clone(), RED)
    } else if p.test.is_none()
        && let Some(n) = ids.iter().position(|&id| b.selected == Some(id))
    {
        note(
            format!("{} · {}", n + 1, catalog().parts[ids[n]].name),
            GOLD,
        )
    } else if b.ids.is_empty() {
        note("Loading plate…", MUTED)
    } else {
        note("Drag to rotate · Tap a number", MUTED)
    };
    layer.child(sheet(
        x,
        y,
        width,
        height,
        col()
            .w_full()
            .gap(7.)
            .child(controls)
            .child(if p.test.is_none() { hint } else { el() })
            .child(contents),
    ))
}
