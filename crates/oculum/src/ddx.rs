//! Differential (decision-tree) tab: simple bedside questions -> three visual patterns ->
//! mechanistic domain areas (autoimmune, blood/vascular, viral, cancer-associated antibody,
//! bacterial, genetic, cortical/mechanical) with discriminating questions and tests.

use oculum_core::{
    Answers, DdxCategory, DdxDomain, DdxMatch, SeenBy, ddx_categories, ddx_category, ddx_lanes, ddx_match,
};
use oculum_vision::{AuraMode, ScenarioId};
use rune::{Color, Cx, El, ScrollSpec, col, el, row};

use crate::state::{AppState, Mode};
use crate::theme::*;

fn dom_color(d: DdxDomain) -> Color {
    hexc(d.color(), ACCENT)
}

fn tri_btn(label: &'static str, active: bool, on_press: impl Fn(&mut AppState) + 'static) -> El {
    el()
        .role("button")
        .focusable(true)
        .grow(1.0)
        .min_w(0.0)
        .min_h(36.0)
        .px(2.0)
        .center()
        .radius(2.0)
        .fill(if active { ACCENT } else { CARD })
        .border(1.0, if active { ACCENT } else { BORDER })
        .hover_fill(if active { ACCENT } else { CARD_HI })
        .press_fill(INSET)
        .child(txt(
            label,
            10.5,
            600.0,
            if active { BG } else { PANEL_TEXT },
        ).shrink().wrap())
        .on_press(move |s: &mut AppState| on_press(s))
}

/// What the reader's three answers point to.
fn reading(s: &AppState) -> Option<DdxMatch> {
    ddx_match(Answers {
        seen_by: match s.ddx_eye {
            0 => SeenBy::OneEye,
            1 => SeenBy::SameSide,
            _ => SeenBy::Unsure,
        },
        brief: s.ddx_time == 0,
        positive: s.ddx_sign == 0,
    })
}

fn eye_label(v: u8) -> &'static str {
    match v {
        0 => "One eye",
        1 => "Both eyes · same side",
        _ => "Not sure",
    }
}

fn time_label(v: u8) -> &'static str {
    match v {
        0 => "Episodic · under 1 hour",
        _ => "Persistent / fixed",
    }
}

fn sign_label(v: u8) -> &'static str {
    match v {
        0 => "Positive · lights / shimmer",
        _ => "Negative · dark / grey / blank",
    }
}

/* -------------------------------------------------------------------------- */
/* Left triage panel                                                          */
/* -------------------------------------------------------------------------- */

fn ddx_left(s: &AppState, m: &Metrics) -> El {
    if !m.left_open {
        return panel_rail(m.left_rail_x(), 8.0, "Open triage questions", true);
    }
    let question_block = |step: &'static str, q: &'static str, choices: El, current: &'static str| {
        col()
            .w_full()
            .gap(4.0)
            .child(
                row()
                    .w_full()
                    .gap(5.0)
                    .center_y()
                    .child(
                        el()
                            .size(16.0, 16.0)
                            .center()
                            .radius(2.0)
                            .fill(ACCENT_DIM)
                            .child(txt(step, 8.2, 700.0, ACCENT_INK)),
                    )
                    .child(txt(q, 9.4, 600.0, TEXT).grow(1.0).min_w(0.0).wrap()),
            )
            .child(choices)
            .child(txt(format!("Now: {current}"), 10.5, 500.0, MUTED).w_full().wrap())
    };
    let body = col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec { stick_bottom: false })
        .padding(8.0)
        .gap(9.0)
        .child(
            col()
                .w_full()
                .gap(2.0)
                .child(eyebrow("DIFFERENTIAL TREE"))
                .child(section_title("Start with the episode")),
        )
        .child(para(
            "Answer three simple questions about ONE episode or visual symptom. Below them you see what the pattern suggests, and the tree highlights the branch that fits.",
            9.4,
            MUTED,
        ))
        .child(question_block(
            "1",
            "Who sees it — one eye or both eyes on the same side?",
            row()
                .w_full()
                .gap(3.0)
                .child(tri_btn("One eye", s.ddx_eye == 0, |s| s.ddx_eye = 0))
                .child(tri_btn("Same side", s.ddx_eye == 1, |s| s.ddx_eye = 1))
                .child(tri_btn("Not sure", s.ddx_eye == 2, |s| s.ddx_eye = 2)),
            eye_label(s.ddx_eye),
        ))
        .child(question_block(
            "2",
            "How long does it last?",
            row()
                .w_full()
                .gap(3.0)
                .child(tri_btn("Under 1 hour", s.ddx_time == 0, |s| s.ddx_time = 0))
                .child(tri_btn("Persistent", s.ddx_time == 1, |s| s.ddx_time = 1)),
            time_label(s.ddx_time),
        ))
        .child(question_block(
            "3",
            "What is seen at the spot?",
            row()
                .w_full()
                .gap(3.0)
                .child(tri_btn("Shimmer / flash", s.ddx_sign == 0, |s| s.ddx_sign = 0))
                .child(tri_btn("Dark / grey", s.ddx_sign == 1, |s| s.ddx_sign = 1)),
            sign_label(s.ddx_sign),
        ))
        .child(rule_line())
        .child(
            col()
                .w_full()
                .gap(4.0)
                .child(block_title("MATCHING PATTERN"))
                .child(match reading(s) {
                    Some(m) => {
                        let c = if m.urgent { RED } else { ACCENT_INK };
                        col()
                            .w_full()
                            .gap(3.0)
                            .padding(7.0)
                            .radius(2.0)
                            .fill(c.alpha(0.08))
                            .border(1.0, c.alpha(0.45))
                            .child(txt(m.title, 11.0, 650.0, c).w_full().wrap())
                            .child(para(m.text, 11.0, PANEL_TEXT))
                            .child(txt(match m.lane.and_then(|i| ddx_lanes().get(i)) {
                                Some(l) => format!("Branch {} of the tree", l.step),
                                None => "Outside the three branches of this case".to_string(),
                            }, 10.5, 600.0, MUTED).w_full().wrap())
                    }
                    None => note("No reading for these answers.", MUTED),
                }),
        )
        .child(
            col()
                .w_full()
                .gap(4.0)
                .padding(7.0)
                .radius(2.0)
                .fill(GOLD_BG.alpha(0.65))
                .border(1.0, GOLD.alpha(0.25))
                .child(block_title("THREE THREADS IN THIS PATIENT").w_full().wrap())
                .child(para("1 · Daily 5–10 min monocular shimmer (episodic, one eye, positive).", 9.0, PANEL_TEXT))
                .child(para("2 · Ten years of fixed monocular 'dead pixels', worse in the right eye (stepwise, persistent).", 9.0, PANEL_TEXT))
                .child(para("3 · Woke with a homonymous half-field loss (both eyes, same side, negative); duration and recovery unknown; hospital records unavailable.", 9.0, PANEL_TEXT))
                .child(note("No single simple diagnosis explains all three; the tree shows why several mechanisms stay on the list.", GOLD)),
        )
        .child(
            col()
                .w_full()
                .gap(3.0)
                .child(block_title("ASK / TEST SAMPLES IN THIS EXCERPT").w_full().wrap())
                .child(para("Select a matching card for the full questions, examples and tests.", 10.5, MUTED)),
        );
    flat_panel(
        m.left_x(),
        8.0,
        m.left_w,
        m.panel_h(),
        "SIMPLE QUESTIONS",
        Some(badge("triage", ACCENT)),
        Some(true),
        body,
    )
}

/* -------------------------------------------------------------------------- */
/* Centre workspace                                                           */
/* -------------------------------------------------------------------------- */

fn open_domain(s: &mut AppState, domain: DdxDomain) {
    s.set_ddx_domain(domain);
    s.right_open = true;
    s.phone_sheet = 2;
}

fn category_chip(domain: DdxDomain, active: bool) -> El {
    let c = dom_color(domain);
    el()
        .role("button")
        .focusable(true)
        .h(36.0)
        .px(6.0)
        .center_y()
        .gap(4.0)
        .radius(2.0)
        .fill(if active { c.alpha(0.14) } else { CARD })
        .border(1.0, if active { c.alpha(0.6) } else { BORDER })
        .hover_fill(CARD_HI)
        .child(el().size(5.0, 5.0).radius(1.0).fill(c))
        .child(txt(domain.label(), 10.5, 600.0, if active { c } else { PANEL_TEXT }))
        .on_press(move |s: &mut AppState| open_domain(s, domain))
}

fn lane_card(lane_idx: usize, s: &AppState, active: bool) -> El {
    let Some(l) = ddx_lanes().get(lane_idx) else { return el() };
    let c = hexc(l.color, ACCENT);
    let mut chips = row().w_full().gap(4.0).flex_wrap();
    for d in l.categories {
        chips = chips.child(category_chip(*d, s.ddx_domain == *d));
    }
    col()
        .w_full()
        .min_w(0.0)
        .gap(6.0)
        .padding(9.0)
        .radius(3.0)
        .fill(if active { c.alpha(0.07) } else { CARD })
        .border(if active { 1.6 } else { 1.0 }, if active { c.alpha(0.65) } else { BORDER })
        .child(
            row()
                .w_full()
                .gap(6.0)
                .center_y()
                .child(
                    el()
                        .size(20.0, 20.0)
                        .center()
                        .radius(2.0)
                        .fill(if active { c } else { c.alpha(0.14) })
                        .child(txt(l.step, 9.4, 700.0, if active { BG } else { c })),
                )
                .child(txt(l.title, 10.8, 650.0, TEXT).grow(1.0).min_w(0.0).wrap())
                .child(badge(if active { "matches" } else { "branch" }, c)),
        )
        .child(para(l.question, 11.5, PANEL_TEXT))
        .child(para(l.summary, 11.0, MUTED))
        .child(
            row()
                .w_full()
                .gap(5.0)
                .center_y()
                .child(txt("→", 11.0, 700.0, c))
                .child(txt("mechanistic areas to consider", 10.5, 650.0, MUTED).grow(1.0).min_w(0.0).wrap()),
        )
        .child(chips)
}

fn category_card(cat: &'static DdxCategory, active: bool) -> El {
    let c = dom_color(cat.domain);
    col()
        .key(format!("ddx-card-{}", cat.domain.id()))
        .role("button")
        .focusable(true)
        .w_full()
        .min_w(0.0)
        .gap(4.0)
        .padding(10.0)
        .radius(3.0)
        .fill(if active { CARD_HI.alpha(0.55) } else { CARD })
        .border(if active { 1.6 } else { 1.0 }, if active { c.alpha(0.75) } else { BORDER })
        .hover_fill(CARD_HI.alpha(0.55))
        .shadow(1.0, 4.0, Color::srgb(0x1e2a34).alpha(0.06))
        .on_press(move |s: &mut AppState| open_domain(s, cat.domain))
        .child(
            row()
                .w_full()
                .justify_between()
                .center_y()
                .child(
                    row()
                        .gap(5.0)
                        .center_y()
                        .child(el().size(6.0, 6.0).radius(1.5).fill(c))
                        .child(txt(cat.domain.short(), 8.4, 700.0, c)),
                )
                .child(txt(if active { "selected" } else { "open →" }, 8.4, 600.0, if active { c } else { MUTED })),
        )
        .child(txt(cat.title, 12.0, 650.0, TEXT).w_full().wrap())
        .child(para(cat.tagline, 11.0, PANEL_TEXT))
        .child(
            row()
                .w_full()
                .gap(4.0)
                .items_start()
                .child(txt("Ask", 8.2, 700.0, c))
                .child(flex_para(cat.ask.first().copied().unwrap_or_default(), 10.5, MUTED)),
        )
        .child(
            row()
                .w_full()
                .gap(4.0)
                .items_start()
                .child(txt("Test", 8.2, 700.0, c))
                .child(flex_para(cat.tests.first().copied().unwrap_or_default(), 10.5, MUTED)),
        )
}

fn ddx_stage(s: &AppState, m: &Metrics) -> El {
    let cw = m.center_w;
    let lane = reading(s).and_then(|m| m.lane);
    let wide = cw >= 620.0;
    let mut root = col()
        .w_full()
        .gap(4.0)
        .padding(9.0)
        .radius(3.0)
        .fill(CARD)
        .border(1.0, BORDER_HI)
        .child(eyebrow("START · CHARACTERISE THE VISUAL SYMPTOM").w_full().wrap())
        .child(txt("Simple questions narrow the anatomy before any test is ordered.", 11.4, 650.0, TEXT).w_full().wrap())
        .child(para(
            "The tree asks about ONE eye vs BOTH eyes on the same side, timing, and whether the phenomenon is positive (lights/shimmer) or negative (dark/blank). That separates pre-chiasmal retinal/optic-nerve disease from retro-chiasmal (homonymous) disease.",
            11.0,
            MUTED,
        ));
    if m.w < 860.0 {
        root = root.child(button("Answer triage questions", true, |s| s.phone_sheet = 1).min_h(38.0));
    }
    let lanes_block = if wide {
        row()
            .w_full()
            .gap(8.0)
            .items_start()
            .child(lane_card(0, s, lane == Some(0)).grow(1.0))
            .child(lane_card(1, s, lane == Some(1)).grow(1.0))
            .child(lane_card(2, s, lane == Some(2)).grow(1.0))
    } else {
        col()
            .w_full()
            .gap(8.0)
            .child(lane_card(0, s, lane == Some(0)))
            .child(row().w_full().justify_center().child(txt("↓", 13.0, 700.0, BORDER_HI)))
            .child(lane_card(1, s, lane == Some(1)))
            .child(row().w_full().justify_center().child(txt("↓", 13.0, 700.0, BORDER_HI)))
            .child(lane_card(2, s, lane == Some(2)))
    };
    let tree_card = section_card(
        if cw < 520.0 { "DECISION TREE" } else { "VISUAL DECISION TREE · PATTERN → MECHANISM" },
        Some(badge(
            match lane {
                Some(0) => "lane A · episodic monocular",
                Some(1) => "lane B · fixed monocular",
                Some(2) => "lane C · homonymous",
                _ => "none of the three",
            },
            ACCENT_INK,
        )),
        col().w_full().gap(8.0).child(root).child(lanes_block),
    );
    // Category cards grid
    let mut grid = el().w_full().min_w(0.0).auto_fit_columns(206.0).gap(8.0);
    for cat in ddx_categories() {
        grid = grid.child(category_card(cat, s.ddx_domain == cat.domain));
    }
    let areas_card = section_card(
        if cw < 420.0 { "MECHANISMS" } else { "MECHANISTIC DOMAIN AREAS · VISUAL SUMMARY" },
        Some(badge("7 areas", MUTED)),
        col()
            .w_full()
            .gap(7.0)
            .child(para(
                "Select an area to read its mechanism, examples, simple questions and the tests that separate it from the alternatives. Colours are used consistently in the tree and cards.",
                9.6,
                MUTED,
            ))
            .child(grid),
    );
    let legend = row().w_full().gap(10.0).flex_wrap().padding(1.0);
    let mut legend = legend;
    for d in DdxDomain::ALL {
        legend = legend.child(
            row()
                .gap(4.0)
                .center_y()
                .child(el().size(6.0, 6.0).radius(1.5).fill(dom_color(d)))
                .child(txt(d.label(), 8.6, 550.0, MUTED)),
        );
    }
    let content = col()
        .w_full()
        .gap(8.0)
        .child(tree_card)
        .child(areas_card)
        .child(section_card("LEGEND", None, legend));
    let workspace = col()
        .key("ddx-scroll")
        .absolute(m.center_x, 8.0)
        .w(cw)
        .h(m.panel_h())
        .scroll(ScrollSpec { stick_bottom: false })
        .child(content);
    el()
        .key("ddx-workspace")
        .w_full()
        .h_full()
        .fill(BG)
        .child(workspace)
}

/* -------------------------------------------------------------------------- */
/* Right detail panel                                                         */
/* -------------------------------------------------------------------------- */

fn ddx_right(s: &AppState, m: &Metrics) -> El {
    if !m.right_open {
        return panel_rail(m.right_rail_x(), 8.0, "Open mechanism detail", false);
    }
    let cat = ddx_category(s.ddx_domain);
    let c = dom_color(cat.domain);
    let mut lanes_here = col().w_full().gap(4.0);
    let mut in_any = false;
    for l in ddx_lanes() {
        if l.categories.contains(&cat.domain) {
            in_any = true;
            lanes_here = lanes_here.child(
                row()
                    .w_full()
                    .gap(6.0)
                    .items_start()
                    .child(
                        el()
                            .w(16.0)
                            .h(16.0)
                            .center()
                            .radius(2.0)
                            .fill(hexc(l.color, ACCENT).alpha(0.14))
                            .child(txt(l.step, 8.2, 700.0, hexc(l.color, ACCENT))),
                    )
                    .child(flex_para(l.title, 9.0, PANEL_TEXT)),
            );
        }
    }
    if !in_any {
        lanes_here = lanes_here.child(note("Considered outside the three main patterns; keep as a comparator only if the history fits.", MUTED));
    }
    let mut examples = col().w_full().gap(4.0);
    for d in cat.diseases {
        examples = examples.child(bullet(*d, c));
    }
    let mut asks = col().w_full().gap(4.0);
    for a in cat.ask {
        asks = asks.child(bullet(*a, ACCENT));
    }
    let mut tests = col().w_full().gap(4.0);
    for t in cat.tests {
        tests = tests.child(bullet(*t, ACCENT));
    }
    let mut content = col()
        .w_full()
        .gap(8.0)
        .child(panel_head("DIFFERENTIAL", cat.title))
        .child(row().w_full().gap(6.0).flex_wrap().child(badge(cat.domain.short(), c)).child(badge("educational reasoning", MUTED)))
        .child(lead(cat.tagline))
        .child(
            col()
                .w_full()
                .gap(3.0)
                .padding(8.0)
                .radius(2.0)
                .fill(INSET)
                .border(1.0, BORDER)
                .child(block_title("WHERE IT SITS IN THE TREE"))
                .child(lanes_here),
        )
        .child(col().w_full().gap(3.0).child(block_title("MECHANISM")).child(para(cat.mechanism, 10.2, PANEL_TEXT)))
        .child(col().w_full().gap(4.0).child(block_title("EXAMPLES")).child(examples))
        .child(col().w_full().gap(4.0).child(block_title("SIMPLE QUESTIONS TO ASK")).child(asks))
        .child(col().w_full().gap(4.0).child(block_title("TESTS THAT DISCRIMINATE")).child(tests))
        .child(
            col()
                .w_full()
                .gap(4.0)
                .padding(8.0)
                .radius(2.0)
                .fill(GOLD_BG.alpha(0.7))
                .border(1.0, GOLD.alpha(0.25))
                .child(block_title("FIT WITH THIS PATIENT"))
                .child(para(cat.patient_fit, 9.8, PANEL_TEXT)),
        )
        .child(note(format!("Caveat · {}", cat.caveat), MUTED));
    if let Some(sid) = cat.scenario {
        content = content.child(
            row()
                .w_full()
                .gap(4.0)
                .flex_wrap()
                .child(button("Open scenario →", false, move |s: &mut AppState| {
                    if let Some(id) = ScenarioId::parse(sid) {
                        s.set_scenario(id);
                        let mech = oculum_core::flash_mechanism(s.flash_mech);
                        if id == ScenarioId::MigraineAura && mech.tia {
                            s.set_aura_mode(AuraMode::Tia);
                        }
                        s.set_mode(Mode::Vision);
                        s.refresh_vision_caches();
                    }
                }))
                .child(button("See flash simulation →", false, move |s: &mut AppState| {
                    // Choose the closest flash simulation for the selected domain.
                    let idx = match s.ddx_domain {
                        DdxDomain::BloodVascular => 0,
                        DdxDomain::CorticalMechanical => 1,
                        _ => 0,
                    };
                    s.set_flash_mech(idx);
                    s.set_mode(Mode::Flashes);
                })),
        );
    }
    if let Some(aid) = cat.atlas_structure {
        content = content.child(button("Inspect anatomy in 3D Atlas →", false, move |s: &mut AppState| {
            s.set_mode(Mode::Atlas);
            s.select_structure(Some(aid));
        }));
    }
    content = content.child(note(
        "Educational reasoning aid only — not a diagnostic protocol, not medical advice. Real decisions require a clinician, examination and validated tests.",
        MUTED,
    ));
    let body = col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec { stick_bottom: false })
        .padding(10.0)
        .child(content);
    flat_panel(
        m.right_x(),
        8.0,
        m.right_w,
        m.panel_h(),
        "MECHANISM DETAIL",
        Some(badge(cat.domain.short(), c)),
        Some(false),
        body,
    )
}

pub fn panels(s: &AppState, _cx: &mut Cx<AppState>, m: &Metrics) -> (El, El, El) {
    (ddx_left(s, m), ddx_stage(s, m), ddx_right(s, m))
}
