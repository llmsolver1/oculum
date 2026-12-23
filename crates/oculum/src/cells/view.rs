//! Cellular scale of the Atlas: rods & cones with their mitochondria, RPE, Bruch's membrane, the
//! two blood supplies (choriocapillaris and the three retinal capillary plexuses), the inner
//! retinal neurons and glia — plus an oxygen / ROS map and "what can kill these cells".

use rune::{
    Color, Cx, Drag, El, MagnifyEvent, Phase, ScrollSpec, ShaderStatus, Shape, Tx, WheelEvent, canvas, col, el, memo, row,
};

use crate::cells::{CELL_TYPES, anchor_world, cell_shader, cell_type, project, stress, two_d};
use crate::eye::view::{atlas_left, flat_bar, stage_btn};
use crate::state::AppState;
use crate::theme::*;

pub fn panels(s: &AppState, cx: &mut Cx<AppState>, m: &Metrics) -> (El, El, El) {
    let detail = (s.cell_stress, super::stage_index(s), s.cell_selected);
    let layout = (m.w.to_bits(), m.main_h.to_bits(), m.right_w.to_bits(), m.right_open);
    (atlas_left(s, m), stage(s, cx, m), memo("cells-inspector", (detail, layout), || right(s, m)))
}

pub(crate) fn list_row(
    label: &'static str,
    sub: &'static str,
    swatch: Color,
    active: bool,
    on: impl Fn(&mut AppState) + 'static,
) -> El {
    row()
        .w_full()
        .gap(7.0)
        .center_y()
        .px(6.0)
        .py(4.0)
        .radius(2.0)
        .role("button")
        .label(label)
        .focusable(true)
        .fill(if active { ACCENT_DIM } else { Color::TRANSPARENT })
        .border(1.0, if active { ACCENT } else { Color::srgb(0xffffff).alpha(0.0) })
        .hover_fill(CARD_HI)
        .child(
            el().size(9.0, 9.0)
                .radius(2.0)
                .fill(swatch)
                .border(1.0, Color::srgb(0x1f2a36).alpha(0.3)),
        )
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(0.0)
                .child(
                    txt(
                        label,
                        9.6,
                        if active { 650.0 } else { 550.0 },
                        if active { ACCENT_INK } else { TEXT },
                    )
                    .w_full()
                    .wrap(),
                )
                .child(txt(sub, 8.0, 500.0, MUTED).w_full().wrap()),
        )
        .on_press(move |s: &mut AppState| on(s))
}

fn tours(s: &AppState) -> El {
    let mut killers = col().w_full().gap(2.0);
    for (i, k) in crate::cells::stresses().iter().enumerate() {
        let c = if i == 0 { GREEN } else { RED };
        killers = killers.child(list_row(k.name, k.kills, c, s.cell_stress == i, move |s| {
            s.circulation.healthy_seconds = 0.;
            s.guide_cell_stress(i);
        }));
    }
    killers
}

fn cell_list(s: &AppState) -> El {
    let mut cells = col().w_full().gap(2.0);
    let query=s.search.text.trim().to_lowercase();
    let mut found=false;
    for c in CELL_TYPES {
        if !query.is_empty() && !c.name.to_lowercase().contains(&query) && !c.layer.to_lowercase().contains(&query){continue;}
        found=true;
        let kind = c.kind;
        cells = cells.child(list_row(
            c.name,
            c.layer,
            Color::srgb(c.color),
            s.cell_selected == Some(kind),
            move |s| {
                s.select_cell((s.cell_selected != Some(kind)).then_some(kind));
            },
        ));
    }
    if found {cells}else{cells.child(lead("No matching retinal cells or layers."))}
}

pub(crate) fn cell_controls(s: &AppState) -> El {
    if !s.search.text.trim().is_empty(){
        return cell_list(s);
    }
    col()
        .w_full()
        .gap(8.0)
        .child(block_title("GUIDED TOURS · HEALTH & DISEASE").w_full().wrap())
        .child(memo("cells-tours", s.cell_stress, || tours(s)))
        .child(block_title("RETINAL CELLS"))
        .child(para(
            "Light travels from the vitreous side, through the inner retina to the rods and cones.",
            10.2,
            PANEL_TEXT,
        ))
        .child(memo("cells-list", s.cell_selected, || cell_list(s)))
}

fn right(s: &AppState, m: &Metrics) -> El {
    if !m.right_open {
        return panel_rail(m.right_rail_x(), 8.0, "Open inspector", false);
    }
    let k = stress(s.cell_stress);
    let stage = super::stage_index(s);
    let mut body = col()
        .key(format!("cell-detail-{}-{:?}", s.cell_stress, s.cell_selected))
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec { stick_bottom: false })
        .padding(10.0)
        .gap(8.0);
    if let Some(c) = s.cell_selected.and_then(cell_type) {
        body = body
            .child(eyebrow(c.layer))
            .child(section_title(c.name).w_full().wrap())
            .child(para(c.role, 10.6, PANEL_TEXT))
            .child(block_title("BLOOD / O₂ SUPPLY"))
            .child(para(c.supply, 10.0, PANEL_TEXT))
            .child(block_title("WHAT KILLS IT"))
            .child(para(c.vulnerability, 10.0, PANEL_TEXT))
            .child(rule_line());
    }
    body = body
        .child(txt("MECHANISM · FROM FIRST PRINCIPLES", 8.4, 650.0, ACCENT))
        .child(txt(k.name, 13.0, 650.0, TEXT).w_full().wrap())
        .child(para(if s.cell_stress==0 { k.kills.to_owned() } else { format!("At risk: {}",k.kills) },10.,PANEL_TEXT))
        .child(para(format!("{} / 4 · {}",stage+1,k.stages[stage].narration),10.6,ACCENT_INK))
        .child(para(k.mechanism, 9.6, PANEL_TEXT))
        .child(txt("TIME COURSE", 8.2, 650.0, MUTED))
        .child(para(k.timescale, 9.4, PANEL_TEXT))
        .child(txt(if s.cell_stress==0 {"EXPLORE"}else{"CLINICAL CLUE"}, 8.2, 650.0, MUTED))
        .child(para(k.clue, 9.4, PANEL_TEXT))
        .child(rule_line())
        .child(txt("OXYGEN & OXIDATION", 8.4, 650.0, ACCENT))
        .child(para(
            "Two blood supplies, two failure modes: the choroid (outer third — RPE, photoreceptors) and the central retinal artery's three capillary plexuses (inner two-thirds — bipolar, amacrine, ganglion cells). Inner-segment mitochondria sit at the oxygen minimum; electrons leaking from complexes I/III make superoxide, and DHA-rich outer-segment discs are easily peroxidised — the reason light, high O2 and failing antioxidants kill photoreceptors.",
            9.2,
            PANEL_TEXT,
        ));
    body = body.child(para(
        "Illustrative teaching model: cell sizes and pO2 values are typical literature values (dark-adapted primate/cat), not patient measurements.",
        8.4,
        MUTED,
    ));
    flat_panel(
        m.right_x(),
        8.0,
        m.right_w,
        m.panel_h(),
        "INSPECTOR",
        Some(badge("CELLS", ACCENT)),
        Some(false),
        body,
    )
}

fn labels(s: &AppState, m: &Metrics, aspect: f32, bar_y: f32) -> El {
    let (w, h) = (m.w, m.main_h);
    let mut layer = el().key("cell-labels").absolute(0.0, 0.0).w(w).h(h);
    if !s.labels {
        return layer;
    }
    let x_min = m.center_x + 4.0;
    let x_max = m.center_x + m.center_w - 4.0;
    let y_min = if s.cell_o2 { 90. } else { 72. };
    let y_max = bar_y - 4.;
    if y_max < y_min + 20. {
        return layer;
    }
    let mut anchors: Vec<(f32, f32, &'static crate::cells::CellType)> = Vec::new();
    for c in CELL_TYPES {
        let p = anchor_world(c, s);
        if let Some((ax, ay)) = project(s, aspect, p, w, h) {
            if ax > x_min && ax < x_max && ay > y_min - 20.0 && ay < y_max + 10.0 {
                anchors.push((ax, ay, c));
            }
        }
    }
    let mid = m.center_x + m.center_w * 0.5;
    let chip_w = |c: &crate::cells::CellType| {
        if m.center_w < 640. {
            78.
        } else {
            c.name.chars().count() as f32 * 5.75 + 32.0
        }
    };
    let mut placed: Vec<(f32, f32, f32, f32, bool, &'static crate::cells::CellType)> = Vec::new();
    // Top / bottom columns would collide with the bars, so: left and right columns sorted by height.
    let (mut lft, mut rgt): (Vec<_>, Vec<_>) = anchors.into_iter().partition(|a| a.0 < mid);
    for (is_right, list) in [(false, &mut lft), (true, &mut rgt)] {
        list.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
        let capacity = ((y_max - y_min + 3.) / 23.) as usize;
        if m.center_w < 640. {
            // Keep short layer names on small screens; the browser lists every cell.
            list.retain(|a| matches!(a.2.kind, 2 | 5 | 6 | 7 | 13 | 15 | 16 | 17) || s.cell_selected == Some(a.2.kind));
        }
        if let Some(selected) = list.iter().position(|a| s.cell_selected == Some(a.2.kind)) {
            if selected >= capacity {
                list.drain(..=selected - capacity);
            }
        }
        list.truncate(capacity);
        let n = list.len();
        if n == 0 {
            continue;
        }
        let y_lim = y_max;
        let mut ys: Vec<f32> = list.iter().map(|a| (a.1 - 9.5).clamp(y_min, y_lim - 20.0)).collect();
        for i in 1..n {
            ys[i] = ys[i].max(ys[i - 1] + 23.0);
        }
        if ys[n - 1] > y_lim - 20.0 {
            ys[n - 1] = y_lim - 20.0;
            for i in (0..n - 1).rev() {
                ys[i] = ys[i].min(ys[i + 1] - 23.0);
            }
        }
        for (i, (ax, ay, c)) in list.iter().copied().enumerate() {
            let cw = chip_w(c);
            let cx = if is_right { x_max - cw - 6.0 } else { x_min + 6.0 };
            placed.push((cx, ys[i].max(y_min), ax, ay, is_right, c));
        }
    }
    let mut shape = Shape::new();
    for (cx, cy, ax, ay, is_right, c) in placed.iter().copied() {
        let sel = s.cell_selected == Some(c.kind);
        let col_l = if sel { ACCENT } else { Color::srgb(0x141c26) };
        let cw = chip_w(c);
        let ey = cy + 9.5;
        let ex = if is_right { cx } else { cx + cw };
        let elbow = if is_right { ex - 12.0 } else { ex + 12.0 };
        shape = shape
            .stroke(
                vec![[ex, ey], [elbow, ey], [ax, ay]],
                if sel { 4.0 } else { 3.4 },
                Color::WHITE.alpha(0.92),
            )
            .stroke(vec![[ex, ey], [elbow, ey], [ax, ay]], if sel { 1.7 } else { 1.1 }, col_l)
            .rounded_rect([ax - 4.0, ay - 4.0, 8.0, 8.0], 4.0, Color::WHITE)
            .rounded_rect([ax - 2.4, ay - 2.4, 4.8, 4.8], 2.4, col_l);
    }
    layer = layer.child(canvas(shape).key("cell-leaders").absolute(0.0, 0.0).size(w, h));
    for (cx, cy, _ax, _ay, _r, c) in placed {
        let kind = c.kind;
        let sel = s.cell_selected == Some(kind);
        let chip = el()
            .key(format!("clbl-{}", kind))
            .role("button")
            .label(c.name)
            .focusable(true)
            .absolute(cx, cy)
            .w(chip_w(c))
            .h(19.0)
            .px(5.0)
            .center_y()
            .gap(5.0)
            .radius(2.0)
            .fill(if sel { ACCENT_DIM } else { glass() })
            .border(1.0, if sel { ACCENT } else { Color::srgb(0xb7c5d2) })
            .child(
                el().size(9.0, 9.0)
                    .radius(2.0)
                    .fill(Color::srgb(c.color))
                    .border(1.0, Color::srgb(0x1f2a36).alpha(0.35)),
            )
            .child(txt(
                if m.center_w >= 640. {
                    c.name
                } else {
                    match kind {
                        1 => "Choroid",
                        2 => "Chorio-cap",
                        3 => "Red cell",
                        4 => "Bruch’s",
                        5 => "RPE",
                        6 => "Rod",
                        7 => "Cone",
                        8 => "Rod IS",
                        9 => "Cone IS",
                        10 => "Nuclei",
                        11 => "Synapse",
                        12 => "Horizontal",
                        13 => "Bipolar",
                        14 => "Amacrine",
                        15 => "Ganglion",
                        16 => "Axons",
                        17 => "Capillary",
                        18 => "Müller",
                        _ => c.layer,
                    }
                },
                8.8,
                if sel { 650.0 } else { 550.0 },
                if sel { ACCENT_INK } else { TEXT },
            ))
            .on_press(move |s: &mut AppState| {
                s.select_cell((s.cell_selected != Some(kind)).then_some(kind));
            })
            .on_hover_change(move |s: &mut AppState, inside: bool, tx: &mut Tx| {
                if inside {
                    s.cell_hovered = Some(kind);
                } else if s.cell_hovered == Some(kind) {
                    s.cell_hovered = None;
                }
                tx.instant();
            });
        layer = layer.child(chip);
    }
    layer
}

fn progression_bar(s: &AppState, center_w: f32) -> El {
    let k = stress(s.cell_stress);
    let inner = (center_w - 16.0 - 2.0).max(160.0);
    let sl = slider(
        "sl-cell-sev",
        "Disease progression",
        s.cell_sev,
        0.0,
        1.0,
        format!("{:.0}%", s.cell_sev * 100.0),
        inner,
        |s| s.cell_sev,
        |s, v| s.set_cell_sev(v),
    );
    let play = stage_btn(
        if s.cell_playing {
            "❚❚ Pause"
        } else if s.cell_sev >= 0.999 {
            "↺ Replay"
        } else {
            "▶ Play"
        },
        s.cell_playing,
        AppState::toggle_cell_play,
    );
    let stage_i = super::stage_index(s);
    let narration = format!("{} / 4 · {}", stage_i + 1, k.stages[stage_i].narration);
    let mut stages = row().w_full().gap(4.);
    for (i, stage) in k.stages.iter().enumerate() {
        stages = stages.child(
            stage_btn(stage.title, i == stage_i, move |s| {
                if s.cell_stress == 0 {
                    s.cell_playing = false;
                    s.circulation.healthy_seconds = i as f64 * 6.;
                } else {
                    // Show the change within each interval rather than its untouched boundary.
                    s.set_cell_sev([0.125, 0.375, 0.625, 1.][i]);
                }
            })
            .grow(1.),
        );
    }
    col()
        .key("cell-tour")
        .w(center_w)
        .gap(4.0)
        .padding(8.0)
        .radius(12.0)
        .fill(glass())
        .border(1.0, glass_border())
        .child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(
                    txt(if center_w < 650. { k.short } else { k.name }, 11.0, 650.0, TEXT)
                        .grow(1.)
                        .min_w(0.)
                        .wrap(),
                )
                .child(play),
        )
        .child(stages)
        .child(
            para(narration, 11., if s.cell_stress == 0 { PANEL_TEXT } else { ACCENT_INK })
                .key("cell-caption")
                .min_h(if center_w < 500. { 55. } else { 37. }),
        )
        .child(if s.cell_stress == 0 { el() } else { sl })
}

fn reset_camera(s: &mut AppState) {
    s.zoom = 1.;
    s.pan = [0., 0.];
    s.orbit_yaw = 0.;
    s.orbit_pitch = 0.;
}

fn cue(s: &AppState, m: &Metrics, aspect: f32, bar_y: f32) -> El {
    let (label, point) = crate::cells::focus(s);
    let top = if m.center_w < 640. { 66. } else { 72. };
    let min_y = top + if s.cell_o2 { 62. } else { 42. };
    let visible = project(s, aspect, point, m.w, m.main_h)
        .filter(|&(x, y)| x >= m.center_x + 10. && x <= m.center_x + m.center_w - 10. && y >= min_y && y <= bar_y - 10.);
    let Some((x, y)) = visible else {
        return row()
            .absolute(m.center_x, top)
            .w(m.center_w)
            .justify_center()
            .child(stage_btn(format!("Locate · {label}"), false, reset_camera));
    };
    let cw = 184_f32.min(m.center_w - 8.);
    let left = m.center_x + (m.center_w - cw) * if x > m.center_x + m.center_w * 0.5 { 0.14 } else { 0.86 };
    let pulse = (s.circulation.time * 4.).sin() as f32;
    let r = 10. + pulse * 2.8;
    let mut sh = Shape::new();
    for (width, col) in [(4., BG), (1.6, GOLD)] {
        sh = sh.line([left + cw * 0.5, top + 14.], [x, y], width, rune::LineCap::Round, col);
    }
    sh = sh
        .rounded_rect([x - r, y - r, 2. * r, 2. * r], r, GOLD.alpha(0.32))
        .rounded_rect([x - 5., y - 5., 10., 10.], 5., BG)
        .rounded_rect([x - 3., y - 3., 6., 6.], 3., GOLD);
    el().absolute(0., 0.)
        .size(m.w, m.main_h)
        .child(canvas(sh).absolute(0., 0.).size(m.w, m.main_h))
        .child(
            el().absolute(left, top)
                .size(cw, 29.)
                .center()
                .radius(10.)
                .fill(BG)
                .border(1., GOLD)
                .child(txt(label, 10.4, 650., ACCENT_INK)),
        )
}

/// "Where am I?" inset: the whole eye with light entering through cornea and lens, a magnifier
/// box on the posterior retina near the fovea, and a mini layer strip matching the cell view
/// (vitreous / light on the left → choroid on the right).
fn eye_context(_s: &AppState) -> El {
    let (w, h) = (236.0_f32, 118.0_f32);
    let sc = 2.35;
    let cx = 70.0;
    let cy = h * 0.5;
    let mut sh = crate::eye::view::eye_localizer(146.0, h, cx, cy, sc, false);
    // Light ray through the pupil and lens to the fovea.
    let gold = Color::srgb(0xf2b233);
    let lens_x = cx - oculum_optics::FrontEye::of_view(0.0, 1.6).lens.apex_z as f32 * sc;
    sh = sh.stroke(
        vec![[2.0, cy - 2.6 * sc], [lens_x, cy - 2.2 * sc], [cx + 10.6 * sc, cy]],
        1.2,
        gold,
    );
    sh = sh.stroke(
        vec![[2.0, cy + 2.6 * sc], [lens_x, cy + 2.2 * sc], [cx + 10.6 * sc, cy]],
        1.2,
        gold,
    );
    // Magnifier box on the retina at the posterior pole.
    let bx = cx + 10.0 * sc;
    let box_ = [bx - 4.0, cy - 7.0, 11.0, 14.0];
    let teal = Color::srgb(0x0f8f8a);
    sh = sh
        .stroke(
            vec![
                [box_[0], box_[1]],
                [box_[0] + box_[2], box_[1]],
                [box_[0] + box_[2], box_[1] + box_[3]],
                [box_[0], box_[1] + box_[3]],
                [box_[0], box_[1]],
            ],
            1.6,
            teal,
        )
        .stroke(vec![[box_[0] + box_[2], box_[1]], [158.0, 8.0]], 1.0, teal)
        .stroke(vec![[box_[0] + box_[2], box_[1] + box_[3]], [158.0, h - 8.0]], 1.0, teal);
    // Mini layer strip (same order and palette as the cell view).
    let strip: [(f32, u32); 9] = [
        (0.10, 0xebd69e), // NFL
        (0.10, 0xcc619e), // GCL
        (0.12, 0xfbf2dc), // IPL
        (0.13, 0x33adb3), // INL
        (0.06, 0xfbeedf), // OPL
        (0.15, 0x5242a0), // ONL
        (0.16, 0xf2b838), // photoreceptor segments
        (0.06, 0x573320), // RPE
        (0.12, 0x9e4d42), // choroid
    ];
    let (x0, x1) = (158.0_f32, w - 4.0);
    let mut x = x0;
    for (frac, c) in strip {
        let ww = (x1 - x0) * frac;
        sh = sh.rect([x, 8.0, ww, h - 16.0], Color::srgb(c));
        x += ww;
    }
    sh = sh.stroke(vec![[x0, 8.0], [x1, 8.0], [x1, h - 8.0], [x0, h - 8.0], [x0, 8.0]], 1.2, teal);
    col()
        .gap(2.0)
        .padding(5.0)
        .radius(3.0)
        .fill(glass())
        .border(1.0, glass_border())
        .child(txt(
            "WHERE YOU ARE · retina near the fovea (~250 µm thick)",
            7.8,
            650.0,
            ACCENT_INK,
        ))
        .child(canvas(sh).key("cells-eye-context").size(w, h))
        .child(txt(
            "light → vitreous · ganglion … photoreceptors · RPE · choroid",
            7.4,
            500.0,
            MUTED,
        ))
}

pub(crate) fn fit_stage(s: &AppState, m: &Metrics) -> (f32, f32) {
    let aspect = (m.w / m.main_h.max(1.0)).clamp(0.35, 3.0);
    let bar_h = if m.center_w < 500. { 170. } else { 152. } - if s.cell_stress == 0 { 33. } else { 0. };
    let bar_y = (m.main_h - 6. - bar_h).max(120.);
    super::set_vertical_fit(if s.cell_o2 { 123. } else { 104. }, bar_y - 6., m.main_h);
    crate::eye::set_section_fit(
        aspect,
        (m.center_x + m.center_w * 0.5) / m.w.max(1.0),
        m.center_w / m.w.max(1.0),
    );
    (aspect, bar_y)
}

// Measure only active frames. A missed wake or a suspended tab must not
// permanently lower quality. Discrete budgets keep Rune's cache size stable.
#[derive(Default)]
struct Cadence {
    previous: Option<i64>,
    pressure: i8,
    tier: usize,
}

impl Cadence {
    fn observe(&mut self, now: i64, active: bool) {
        if !active {
            self.previous = None;
            self.pressure = 0;
            return;
        }
        let Some(last) = self.previous else {
            self.previous = Some(now);
            return;
        };
        let dt = now - last;
        if (0..6).contains(&dt) {
            return; // multiple view builds for one commit
        }
        self.previous = Some(now);
        match dt {
            6..=43 => self.pressure = self.pressure.max(0) + 1,
            56..=1500 => self.pressure = self.pressure.min(0) - 1,
            _ => self.pressure = 0,
        }
        if self.pressure <= -3 {
            self.tier = (self.tier + 1).min(2);
            self.pressure = 0;
        } else if self.pressure >= 24 {
            self.tier = self.tier.saturating_sub(1);
            self.pressure = 0;
        }
    }
}

fn raster_budget(s: &AppState, cx: &Cx<AppState>, draft: bool, active: bool) -> f32 {
    thread_local! {
        static CADENCE: std::cell::RefCell<[Cadence; 2]> = Default::default();
    }
    let flat = two_d(s);
    let tier = CADENCE.with_borrow_mut(|modes| {
        let cadence = &mut modes[flat as usize];
        cadence.observe(cx.unix_ms(), active);
        cadence.tier
    });
    // raster_layer sizes are logical; shader invocations are physical pixels.
    let scale = cx.env().scale.max(1.);
    let pixels = if draft {
        let budgets = if flat { [420_000., 240_000., 140_000.] } else { [210_000., 130_000., 80_000.] };
        budgets[tier]
    } else {
        match s.quality {
            crate::state::Quality::Performance => if flat { 840_000. } else { 500_000. },
            crate::state::Quality::Balanced => if flat { 1_800_000. } else { 1_200_000. },
            crate::state::Quality::Cinematic => f32::INFINITY,
        }
    };
    pixels / (scale * scale)
}

fn stage(s: &AppState, cx: &mut Cx<AppState>, m: &Metrics) -> El {
    let (aspect, bar_y) = fit_stage(s, m);
    let narrow = m.center_w < 640.;
    let draft = s.pointer_drag || s.auto_rotate || s.interact_until > 0.0;
    let active = draft || (s.cell_playing && !two_d(s));
    let budget = raster_budget(s, cx, draft, active);
    #[cfg(target_arch="wasm32")]
    let (surface,status)=crate::eye::tiles::retina::surface(s,cx,m.w,m.main_h,aspect,draft,budget);
    #[cfg(not(target_arch="wasm32"))]
    let (surface,status)=(crate::eye::raster_layer(cell_shader(s,aspect,draft),m.w,m.main_h,budget),cx.shader_status(&super::shader_spec()));
    let main_h = m.main_h;
    let mut host = el()
        .key("atlas-host")
        .w_full()
        .h_full()
        .fill(STAGE)
        .on_wheel(move |s: &mut AppState, ev: WheelEvent, tx: &mut Tx| {
            if ev.touch {
                // Two fingers moving together pan, as right-drag does.
                if two_d(s) {
                    let k = 2.0 / main_h.max(1.0);
                    s.pan = [s.pan[0] + ev.dx * k, s.pan[1] - ev.dy * k];
                } else {
                    let k = crate::eye::mm_per_px(&crate::cells::cell_cfg(s), main_h);
                    s.pan = [s.pan[0] - ev.dx * k, s.pan[1] + ev.dy * k];
                }
                s.mark_interaction();
                tx.instant();
                tx.wake_after(std::time::Duration::from_millis(60));
                return true;
            }
            let raw = if ev.dy.abs() > 0.01 { ev.dy } else { ev.dx };
            if raw.abs() < 0.001 && ev.ticks.is_none() {
                return false;
            }
            // Same handling as the eye stage: notched wheel ~16% per line, trackpad deltas smooth.
            let amount = if let Some(t) = ev.ticks {
                if t.abs() > 1e-4 {
                    t * 0.16
                } else if ev.precise {
                    raw * 0.0012
                } else {
                    raw.signum() * 0.16
                }
            } else if ev.precise {
                raw * 0.0012
            } else {
                raw.signum() * 0.16
            };
            if amount.abs() < 1e-5 {
                return false;
            }
            s.zoom = (s.zoom * amount.exp()).clamp(0.45, 4.0);
            s.mark_interaction();
            tx.instant();
            tx.wake_after(std::time::Duration::from_millis(60));
            true
        })
        .on_magnify(|s: &mut AppState, ev: MagnifyEvent, tx: &mut Tx| {
            // Accept the zero-delta Began: declining it gives the whole pinch away.
            if ev.delta.abs() < 1e-5 {
                return true;
            }
            s.zoom = (s.zoom * (1.0 + ev.delta).clamp(0.6, 1.4)).clamp(0.45, 4.0);
            s.mark_interaction();
            tx.instant();
            true
        })
        .child(
            el().key("cells-view")
                .w_full()
                .h_full()
                .fill(STAGE)
                .child(surface)
                .on_pointer_move_local(|s: &mut AppState, p, tx| {
                    if !p.pressing && !s.pointer_drag {
                        crate::picking::request(s, tx, p.w, p.h, p.x, p.y, false);
                    }
                })
                .on_hover_change(|s: &mut AppState, inside, _| {
                    if !inside {
                        crate::picking::leave(s);
                    }
                })
                .on_drag(move |s: &mut AppState, d: &mut Drag, tx: &mut Tx| match d.phase {
                    Phase::Down => {
                        s.drag_yaw = s.orbit_yaw;
                        s.drag_pitch = s.orbit_pitch;
                        s.drag_pan = s.pan;
                        s.pointer_drag = true;
                        let mods = d.press_mods();
                        d.data = if s.pan_mode || mods.shift || mods.ctrl || mods.alt || two_d(s) {
                            1.0
                        } else {
                            0.0
                        };
                    }
                    Phase::Move if d.data > 0.5 => {
                        if two_d(s) {
                            let k = 2.0 / d.h.max(1.0);
                            s.pan = [s.drag_pan[0] + d.dx * k, s.drag_pan[1] - d.dy * k];
                        } else {
                            let k = crate::eye::mm_per_px(&crate::cells::cell_cfg(s), d.h);
                            s.pan = [s.drag_pan[0] - d.dx * k, s.drag_pan[1] + d.dy * k];
                        }
                        tx.instant();
                    }
                    Phase::Move => {
                        if !two_d(s) {
                            s.orbit_yaw = (s.drag_yaw - d.dx * 0.006).clamp(-1.3, 1.3);
                            s.orbit_pitch = (s.drag_pitch + d.dy * 0.005).clamp(-1.0, 1.0);
                        }
                        tx.instant();
                    }
                    Phase::Up => {
                        s.pointer_drag = false;
                        // A cancelled press is the first finger of a pinch, not a tap.
                        if !d.cancelled() && d.dx.abs() + d.dy.abs() < 5.0 {
                            crate::picking::request(s, tx, d.w, d.h, d.x, d.y, true);
                        } else {
                            s.mark_interaction();
                        }
                        tx.instant();
                        tx.wake_after(std::time::Duration::from_millis(60));
                    }
                }),
        )
        .child(labels(s, m, aspect, bar_y));
    let cam = flat_bar(row().gap(3.0).center_y().child(txt(
        if m.center_w < 640.0 {
            if two_d(s) { "2D" } else { "3D · drag to orbit" }
        } else if two_d(s) {
            if s.cell_histo {
                "H&E histology section · light enters from the left"
            } else {
                "Cell illustration · light enters from the left (vitreous)"
            }
        } else {
            "Cellular retina · 3D · drag to orbit · right-drag to pan"
        },
        9.0,
        600.0,
        PANEL_TEXT,
    )));
    let tools = row()
        .gap(3.0)
        .center_y()
        .child(stage_btn("Labels", s.labels, |s: &mut AppState| s.toggle_labels()))
        .child(stage_btn(
            if narrow { "O₂ / ROS" } else { "O₂ / ROS map" },
            s.cell_o2,
            |s: &mut AppState| s.cell_o2 = !s.cell_o2,
        ))
        .child(stage_btn("3D", !two_d(s), |s| s.set_dimension_2d(false)))
        .child(stage_btn(
            if narrow { "2D" } else { "Illustration" },
            two_d(s) && !s.cell_histo,
            |s: &mut AppState| {
                s.cell_histo = false;
                if !two_d(s) {
                    s.set_dimension_2d(true);
                }
            },
        ))
        .child(stage_btn(
            if narrow { "H&E" } else { "H&E histology" },
            two_d(s) && s.cell_histo,
            |s: &mut AppState| {
                s.cell_histo = true;
                if !two_d(s) {
                    s.set_dimension_2d(true);
                }
            },
        ));
    let zoom = row()
        .gap(3.0)
        .center_y()
        .child(stage_btn("−", false, |s: &mut AppState| {
            s.zoom = (s.zoom / 1.2).clamp(0.45, 4.0)
        }))
        .child(
            txt(format!("{:.0}%", s.zoom * 100.0), 8.8, 650.0, PANEL_TEXT)
                .w(38.0)
                .align(rune::Align::Center),
        )
        .child(stage_btn("+", false, |s: &mut AppState| {
            s.zoom = (s.zoom * 1.2).clamp(0.45, 4.0)
        }))
        .child(stage_btn("Fit", false, reset_camera))
        .child(stage_btn("Pan", s.pan_mode, |s: &mut AppState| s.pan_mode = !s.pan_mode));
    // Narrow stages: two rows so nothing overflows the centre column.
    let view = if narrow {
        flat_bar(col().gap(3.0).child(tools).child(zoom.justify_center()))
    } else {
        flat_bar(
            row()
                .gap(3.0)
                .center_y()
                .child(tools)
                .child(el().size(1.0, 13.0).fill(BORDER))
                .child(zoom),
        )
    };
    if !narrow {
        host = host.child(row().absolute(m.center_x, 5.).w(m.center_w).justify_center().child(cam));
    }
    host = host
        .child(
            row()
                .absolute(m.center_x, if narrow { 5. } else { 35. })
                .w(m.center_w)
                .justify_center()
                .child(view.key("cell-tools")),
        )
        .child(
            col()
                .absolute(m.center_x, bar_y)
                .w(m.center_w)
                .child(progression_bar(s, m.center_w)),
        );
    let loading = status == ShaderStatus::Pending || status == ShaderStatus::Failed;
    if !s.labels && !loading {
        host = host.child(cue(s, m, aspect, bar_y));
    }
    if s.cell_stress == 0 && m.center_w > 910. && m.main_h > 870. && !s.labels {
        host = host.child(
            col()
                .absolute(m.center_x + m.center_w - 262., bar_y - 165.)
                .child(memo("cells-eye-context", (), || eye_context(s))),
        );
    }
    if s.cell_o2 {
        // Colour key for the oxygen map.
        let mut key = row().gap(0.0);
        for c in &[0x331a73u32, 0x1a73d9, 0x33c773, 0xfac733, 0xe6382a] {
            key = key.child(el().size(10.0, 7.0).fill(Color::srgb(*c)));
        }
        host = host.child(
            row()
                .absolute(
                    m.center_x + m.center_w * 0.5 - 115.,
                    if s.labels {
                        68.
                    } else if narrow {
                        98.
                    } else {
                        103.
                    },
                )
                .w(230.)
                .center()
                .gap(4.)
                .padding(3.0)
                .radius(3.0)
                .fill(glass())
                .border(1.0, glass_border())
                .child(txt("0", 8.8, 600., PANEL_TEXT))
                .child(key)
                .child(txt("70 mmHg · green sparks = ROS", 8.8, 600.0, PANEL_TEXT)),
        );
    }
    if loading {
        let tick=(cx.unix_ms()/80) as usize;
        let mut shape=Shape::new();
        for i in 0..12 {
            let a=i as f32*std::f32::consts::TAU/12.;
            let fade=((i+12-tick%12)%12) as f32/12.;
            shape=shape.rounded_rect([14.+12.*a.cos(),14.+12.*a.sin(),4.,4.],2.,GOLD.alpha(1.-0.85*fade));
        }
        host = host.child(col().absolute(m.center_x, (bar_y*0.5).max(102.)).w(m.center_w).gap(8.).center()
            .child(if status==ShaderStatus::Pending {canvas(shape).size(32.,32.)}else{el()})
            .child(txt(
            if status == ShaderStatus::Failed {
                "Cellular shader could not start in this browser"
            } else {
                if two_d(s){"Loading 2D retinal cells…"}else{"Loading 3D retinal cells…"}
            },
            10.0,
            600.0,
            if status == ShaderStatus::Failed { RED } else { Color::WHITE },
        )));
    }
    host
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn throttled_playback_backs_off_and_recovers_without_counting_idle_time() {
        let mut cadence = Cadence::default();
        for i in 0..=6 {
            cadence.observe(i * 100, true);
            cadence.observe(i * 100 + 1, true);
        }
        assert_eq!(cadence.tier, 2);
        cadence.observe(700, false);
        cadence.observe(10_000, true);
        for i in 1..=48 {
            cadence.observe(10_000 + i * 33, true);
            assert_eq!(cadence.tier, 2 - i as usize / 24);
        }
        cadence.observe(60_000, true);
        assert_eq!(cadence.tier, 0);
    }

    #[test]
    fn rune_mobile_tours_fit_the_stage() {
        fn phone(s: &AppState, cx: &mut Cx<AppState>) -> El {
            stage(s, cx, &Metrics::compute(320., 568., false, false))
        }
        let m = Metrics::compute(320., 568., false, false);
        let mut s = AppState::new();
        s.micro = true;
        let mut rt = rune::Runtime::new(s, phone, (m.w, m.main_h), rune::Env::new(true, 2.));
        for stress in 0..crate::cells::STRESS_KEYS.len() {
            for step in 0..4 {
                rt.update(|s, tx| {
                    s.guide_cell_stress(stress);
                    s.set_cell_sev(step as f32 * 0.25);
                    s.circulation.healthy_seconds = step as f64 * 6.;
                    tx.instant();
                });
                rt.frame(1. / 60.);
                let rows = rt.elements();
                let rect = |key: &str| rows.iter().find(|e| e.key.as_deref() == Some(key)).unwrap().rect;
                for key in ["cell-tools", "cell-tour", "cell-caption"] {
                    let [x, y, w, h] = rect(key);
                    assert!(
                        w > 0. && h > 0. && x >= 0. && y >= 0. && x + w <= m.w && y + h <= m.main_h,
                        "{key} at {x},{y} {w}×{h}, tour {stress} step {step}"
                    );
                }
                let [_, y, _, h] = rect("cell-caption");
                if stress != 0 {
                    assert!(y + h <= rect("sl-cell-sev")[1]);
                }
            }
        }
    }

    #[test]
    fn tour_markers_clear_the_tools_and_captions() {
        let mut s = AppState::new();
        s.micro = true;
        for (w, h) in [(320., 568.), (390., 844.), (860., 640.), (1440., 900.)] {
            let m = Metrics::compute(w, h, true, true);
            for stress in 0..crate::cells::STRESS_KEYS.len() {
                s.guide_cell_stress(stress);
                for step in 0..4 {
                    if stress == 0 {
                        s.circulation.advance(6., 0, 0.);
                    } else {
                        s.set_cell_sev([0.125, 0.375, 0.625, 1.][step]);
                    }
                    for flat in [false, true] {
                        s.set_dimension_2d(flat);
                        let (aspect, bottom) = fit_stage(&s, &m);
                        let (name, point) = crate::cells::focus(&s);
                        let (x, y) = project(&s, aspect, point, w, m.main_h).unwrap();
                        assert!(
                            x >= m.center_x + 12. && x <= m.center_x + m.center_w - 12. && y >= 135. && y <= bottom - 12.,
                            "{name} at ({x},{y}) in {w}×{h}, 2D={flat}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn deep_ischaemia_stops_only_deep_flow_and_reperfusion_resumes_in_place() {
        let mut flow = crate::cells::Circulation::default();
        flow.advance(1., 0, 0.);
        let before = flow.travel;
        flow.advance(2., 10, 1.);
        assert_eq!(flow.travel[2], before[2]);
        assert!(flow.travel[0] > before[0] && flow.travel[1] > before[1]);
        flow.advance(0.1, 0, 0.);
        assert!((0.84..0.96).contains(&(flow.travel[2] - before[2])));
    }
}
