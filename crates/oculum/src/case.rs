//! Case Dossier tab: structured narrative, timeline, evidence-tiered hypotheses, red flags,
//! rendered as a flat technical document workspace with floating contents and reading guide.

use oculum_core::case::{EvidenceTier, dossier, hypotheses_by_tier, sorted_timeline};
use oculum_vision::{AuraMode, ScenarioId};
use rune::{Color, Cx, El, ScrollSpec, col, el, row};

use crate::state::{AppState, Mode, evidence_color, tier_color};
use crate::theme::*;

const SECTIONS: [(&str, &str); 10] = [
    ("01", "Snapshot & demographics"),
    ("02", "Timeline"),
    ("03", "Symptom clusters"),
    ("04", "Previous investigations"),
    ("05", "Hypothesis matrix"),
    ("06", "The one-time \"bad weed\" exposure"),
    ("07", "VZV meningitis (May–June 2025)"),
    ("08", "October 10, 2026 — half of vision gone"),
    ("09", "Red flags"),
    ("10", "Open questions to resolve"),
];

fn inset_box(content: El) -> El {
    col()
        .w_full()
        .min_w(0.0)
        .gap(4.0)
        .padding(8.0)
        .radius(2.0)
        .fill(INSET)
        .border(1.0, BORDER)
        .child(content)
}

fn flex_strong(content: impl Into<String>, size: f32, color: rune::Color) -> El {
    rune::text(content.into())
        .font(body_style(size, 600.0))
        .color(color)
        .grow(1.0)
        .min_w(0.0)
        .wrap()
}

fn case_section(num: &'static str, title: &'static str, body: El) -> El {
    col()
        .w_full()
        .min_w(0.0)
        .radius(3.0)
        .fill(CARD)
        .border(1.0, BORDER)
        .shadow(1.0, 4.0, rune::Color::srgb(0x1e2a34).alpha(0.07))
        .clip_rounded(3.0)
        .child(
            row().w_full().gap(8.0).px(10.0).py(9.0).center_y().fill(PANEL_HEAD)
                .child(txt(num, 10.5, 700.0, ACCENT))
                .child(flex_strong(title, 12.0, TEXT)),
        )
        .child(col().w_full().min_w(0.0).padding(10.0).gap(7.0).child(body))
}

/* -------------------------------------------------------------------------- */
/* Left contents                                                              */
/* -------------------------------------------------------------------------- */

fn case_left(_s: &AppState, m: &Metrics) -> El {
    if !m.left_open {
        return panel_rail(m.left_rail_x(), 8.0, "Open case contents", true);
    }
    let mut toc = col().w_full().gap(0.0);
    for (num, title) in SECTIONS {
        toc = toc.child(
            row()
                .w_full()
                .gap(6.0)
                .px(3.0)
                .py(4.0)
                .center_y()
                .border_sides([0.0, 0.0, 1.0, 0.0], BORDER.alpha(0.55))
                .child(txt(num, 8.4, 700.0, ACCENT))
                .child(flex_para(title, 9.6, PANEL_TEXT)),
        );
    }
    let tier_row = |name: &'static str, color: rune::Color, desc: &'static str| {
        row()
            .w_full()
            .gap(6.0)
            .items_start()
            .child(el().w(86.0).child(badge(name, color)))
            .child(flex_para(desc, 10.5, MUTED))
    };
    let body = col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec { stick_bottom: false })
        .padding(8.0)
        .gap(8.0)
        .child(
            col()
                .w_full()
                .gap(2.0)
                .child(eyebrow("CASE DOSSIER"))
                .child(section_title("Contents")),
        )
        .child(button("Simulate the patient case", true, |s| s.set_mode(Mode::Simulation)))
        .child(toc)
        .child(rule_line())
        .child(
            col()
                .w_full()
                .gap(5.0)
                .child(block_title("EVIDENCE TIERS"))
                .child(tier_row("case", GOLD, "directly described in the narrative."))
                .child(tier_row("plausible", BLUE, "fits several features but unproven."))
                .child(tier_row("speculative", PURPLE, "mechanistic hypothesis without data."))
                .child(tier_row("comparator", MUTED, "teaching contrast, not necessarily present.")),
        )
        .child(note(
            "No raw OCT, OCT-A, FAF, visual fields, ERG, MRI, CSF or hospital records were available. Nothing here is a diagnosis.",
            GOLD,
        ));
    flat_panel(
        m.left_x(),
        8.0,
        m.left_w,
        m.panel_h(),
        "CONTENTS",
        Some(badge("case-report", GOLD)),
        Some(true),
        body,
    )
}

/* -------------------------------------------------------------------------- */
/* Centre document                                                            */
/* -------------------------------------------------------------------------- */

fn hypo_filter_btn(label: String, active: bool, filter: Option<EvidenceTier>) -> El {
    button(label, active, move |s: &mut AppState| s.set_hypothesis_filter(filter)).min_h(36.0)
}

fn hypothesis_card(h: &oculum_core::Hypothesis) -> El {
    let colr = tier_color(h.tier);
    let mut fit = col().w_full().gap(3.0);
    for f in h.fit {
        fit = fit.child(bullet(*f, GREEN));
    }
    let mut gaps = col().w_full().gap(3.0);
    for g in h.gaps {
        gaps = gaps.child(bullet(*g, RED));
    }
    let mut tests = col().w_full().gap(3.0);
    for t in h.tests {
        tests = tests.child(bullet(*t, ACCENT));
    }
    let mut card = col()
        .key(format!("hyp-{}", h.id))
        .w_full()
        .min_w(0.0)
        .padding(9.0)
        .gap(6.0)
        .radius(3.0)
        .fill(CARD)
        .border(1.0, BORDER)
        .child(
            row()
                .w_full()
                .justify_between()
                .center_y()
                .child(txt(h.id, 9.4, 700.0, colr))
                .child(badge(h.tier.label(), colr)),
        )
        .child(txt(h.title, 12.2, 650.0, TEXT).w_full().wrap())
        .child(para(h.summary, 10.3, PANEL_TEXT))
        .child(inset_box(col().w_full().gap(3.0).child(txt("FIT", 8.4, 700.0, GREEN)).child(fit)))
        .child(inset_box(col().w_full().gap(3.0).child(txt("GAPS / COUNTER-EVIDENCE", 8.4, 700.0, RED)).child(gaps)))
        .child(inset_box(col().w_full().gap(3.0).child(txt("DISCRIMINATING TESTS", 8.4, 700.0, ACCENT_INK)).child(tests)))
        .child(note(format!("Tags · {}", h.tags.join(" · ")), MUTED));
    if let Some(sid) = h.scenario_id {
        let is_h7 = h.id == "H7";
        card = card.child(
            row()
                .w_full()
                .gap(6.0)
                .child(button("View scenario →", false, move |s: &mut AppState| {
                    if let Some(id) = ScenarioId::parse(sid) {
                        s.set_scenario(id);
                        if is_h7 {
                            // H7 is the TIA/stroke hypothesis: open the persistent TIA comparator, not aura.
                            s.set_aura_mode(AuraMode::Tia);
                        }
                        s.set_mode(Mode::Vision);
                        s.refresh_vision_caches();
                    }
                })),
        );
    }
    card
}

fn case_stage(s: &AppState, m: &Metrics) -> El {
    let d = dossier();
    let cw = m.center_w;

    // Hero ------------------------------------------------------------------
    let chips_grid = el().w_full().min_w(0.0).auto_fit_columns(150.0).gap(6.0);
    let mut chips = chips_grid;
    for chip in d.snapshot_chips.iter() {
        chips = chips.child(
            col()
                .w_full()
                .min_w(0.0)
                .gap(2.0)
                .padding(8.0)
                .radius(2.0)
                .fill(INSET)
                .border(1.0, BORDER)
                .child(block_title(chip.label).w_full().wrap())
                .child(
                    rune::text(chip.value.to_string())
                        .font(body_style(10.3, 600.0))
                        .color(TEXT)
                        .w_full()
                        .wrap(),
                ),
        );
    }
    let hero = section_card(
        "CASE DOSSIER",
        Some(badge("narrative · not a diagnosis", GOLD)),
        col()
            .w_full()
            .gap(8.0)
            .child(eyebrow("PATIENT IDENTIFIER \"PATIENT\" · EVIDENCE-TIERED").w_full().wrap())
            .child(
                rune::text("Ten years of dead pixels, shimmer, and a half-vision morning".to_string())
                    .font(body_style(19.0, 650.0))
                    .color(TEXT)
                    .w_full()
                    .wrap(),
            )
            .child(para(d.summary, 11.2, PANEL_TEXT))
            .child(
                col()
                    .w_full()
                    .gap(3.0)
                    .padding(8.0)
                    .radius(2.0)
                    .fill(GOLD_BG.alpha(0.7))
                    .border(1.0, GOLD.alpha(0.25))
                    .child(para(d.disclaimer, 10.3, GOLD)),
            )
            .child(col().w_full().gap(4.0).child(block_title("SNAPSHOT")).child(chips)),
    );

    // 01 snapshot -----------------------------------------------------------
    let sec01 = case_section(
        "01",
        "Snapshot & demographics",
        col()
            .w_full()
            .gap(6.0)
            .child(para(d.patient.context, 10.8, PANEL_TEXT))
            .child(inset_box(
                col()
                    .w_full()
                    .gap(3.0)
                    .child(txt(
                        "ARE AGE, SEX, ETHNICITY, SMOKING AND FAMILY HISTORY CLINICALLY RELEVANT?",
                        10.5,
                        700.0,
                        ACCENT_INK,
                    ).w_full().wrap())
                    .child(para(d.patient.demographics_note, 10.6, PANEL_TEXT)),
            )),
    );

    // 02 timeline -----------------------------------------------------------
    let mut tl = col().w_full().gap(6.0);
    for e in sorted_timeline() {
        let ev_col = match e.evidence.id() {
            "reported" => GOLD,
            "documented" => ACCENT,
            _ => MUTED,
        };
        let dot = if e.highlight { GOLD } else { BORDER_HI };
        tl = tl.child(
            row()
                .w_full()
                .gap(7.0)
                .items_start()
                .child(
                    col()
                        .w(12.0)
                        .items_center()
                        .child(el().size(8.0, 8.0).mt(9.0).radius(4.0).fill(dot).border(1.0, if e.highlight { GOLD } else { BORDER_HI })),
                )
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(3.0)
                        .padding(8.0)
                        .radius(2.0)
                        .fill(if e.highlight { GOLD_BG.alpha(0.45) } else { INSET })
                        .border(1.0, if e.highlight { GOLD.alpha(0.30) } else { BORDER })
                        .child(
                            row()
                                .w_full()
                                .justify_between()
                                .gap(6.0)
                                .center_y()
                                .child(flex_strong(e.date_label, 10.5, GOLD))
                                .child(badge(e.evidence.label(), ev_col)),
                        )
                        .child(txt(e.title, 11.4, 650.0, TEXT).w_full().wrap())
                        .child(para(e.detail, 10.2, PANEL_TEXT)),
                ),
        );
    }
    let sec02 = case_section("02", "Timeline", tl);

    // 03 clusters -----------------------------------------------------------
    let mut clusters = col().w_full().gap(6.0);
    for c in d.symptom_clusters {
        let mut items = col().w_full().gap(3.0);
        for it in c.items {
            items = items.child(bullet(*it, ACCENT));
        }
        clusters = clusters.child(inset_box(
            col()
                .w_full()
                .gap(5.0)
                .child(txt(c.title, 11.4, 650.0, TEXT).w_full().wrap())
                .child(items)
                .child(para(c.interpretation, 10.0, MUTED)),
        ));
    }
    let sec03 = case_section("03", "Symptom clusters — what belongs together?", clusters);

    // 04 investigations -----------------------------------------------------
    let mut inv = col().w_full().gap(0.0);
    for it in d.investigations {
        let sc = if it.status.id() == "reported-normal" { GOLD } else { MUTED };
        inv = inv.child(
            col()
                .w_full()
                .gap(2.0)
                .py(6.0)
                .border_sides([0.0, 0.0, 1.0, 0.0], BORDER)
                .child(
                    row()
                        .w_full()
                        .justify_between()
                        .gap(6.0)
                        .center_y()
                        .child(flex_strong(it.name, 10.2, PANEL_TEXT))
                        .child(badge(it.status.label(), sc)),
                )
                .child(para(it.note, 9.5, MUTED)),
        );
    }
    let sec04 = case_section(
        "04",
        "Previous investigations",
        col()
            .w_full()
            .gap(5.0)
            .child(note(
                "No raw OCT, OCT-A, FAF, visual field, ERG, MRI, CSF or hospital files are available. \"Reported normal\" is a patient report, not a reviewed study.",
                MUTED,
            ))
            .child(inv),
    );

    // 05 hypothesis matrix --------------------------------------------------
    let cur = s.hypothesis_filter;
    let counts = |t: Option<EvidenceTier>| hypotheses_by_tier(t).len();
    let filters = row()
        .w_full()
        .gap(4.0)
        .flex_wrap()
        .child(hypo_filter_btn(format!("All ({})", counts(None)), cur.is_none(), None))
        .child(hypo_filter_btn(format!("Plausible ({})", counts(Some(EvidenceTier::Plausible))), cur == Some(EvidenceTier::Plausible), Some(EvidenceTier::Plausible)))
        .child(hypo_filter_btn(format!("Speculative ({})", counts(Some(EvidenceTier::Speculative))), cur == Some(EvidenceTier::Speculative), Some(EvidenceTier::Speculative)))
        .child(hypo_filter_btn(format!("Case ({})", counts(Some(EvidenceTier::Case))), cur == Some(EvidenceTier::Case), Some(EvidenceTier::Case)))
        .child(hypo_filter_btn(format!("Comparator ({})", counts(Some(EvidenceTier::Comparator))), cur == Some(EvidenceTier::Comparator), Some(EvidenceTier::Comparator)));
    let mut hyps = col().w_full().gap(7.0);
    for h in hypotheses_by_tier(cur) {
        hyps = hyps.child(hypothesis_card(h));
    }
    let sec05 = case_section(
        "05",
        "Hypothesis matrix",
        col()
            .w_full()
            .gap(6.0)
            .child(para("Fit, gaps and the tests that would actually distinguish each hypothesis. Tiers are deliberate: plausible, speculative and comparator are not diagnoses.", 10.3, PANEL_TEXT))
            .child(filters)
            .child(hyps),
    );

    // 06 exposure -----------------------------------------------------------
    let mut ex_cards = col().w_full().gap(6.0);
    for sc in d.exposure_analysis.scenarios {
        ex_cards = ex_cards.child(inset_box(
            col()
                .w_full()
                .gap(3.0)
                .child(txt(sc.label, 10.6, 650.0, TEXT).w_full().wrap())
                .child(para(sc.detail, 10.0, PANEL_TEXT)),
        ));
    }
    let mut ex_unknowns = col().w_full().gap(3.0);
    for u in d.exposure_analysis.unknowns {
        ex_unknowns = ex_unknowns.child(bullet(*u, GOLD));
    }
    let sec06 = case_section(
        "06",
        "The one-time \"bad weed\" exposure",
        col()
            .w_full()
            .gap(6.0)
            .child(para(d.exposure_analysis.intro, 10.6, PANEL_TEXT))
            .child(ex_cards)
            .child(inset_box(col().w_full().gap(4.0).child(txt("UNKNOWNS", 8.4, 700.0, GOLD)).child(ex_unknowns))),
    );

    // 07 VZV ----------------------------------------------------------------
    let mut vzv_cards = col().w_full().gap(6.0);
    for sc in d.vzv_analysis.possibilities {
        vzv_cards = vzv_cards.child(inset_box(
            col()
                .w_full()
                .gap(3.0)
                .child(txt(sc.label, 10.6, 650.0, TEXT).w_full().wrap())
                .child(para(sc.detail, 10.0, PANEL_TEXT)),
        ));
    }
    let mut vzv_unknowns = col().w_full().gap(3.0);
    for u in d.vzv_analysis.unknowns {
        vzv_unknowns = vzv_unknowns.child(bullet(*u, GOLD));
    }
    let sec07 = case_section(
        "07",
        "VZV meningitis (May–June 2025)",
        col()
            .w_full()
            .gap(6.0)
            .child(para(d.vzv_analysis.intro, 10.6, PANEL_TEXT))
            .child(vzv_cards)
            .child(inset_box(
                col()
                    .w_full()
                    .gap(4.0)
                    .child(txt("UNKNOWNS REQUIRING RECORDS", 8.4, 700.0, GOLD))
                    .child(vzv_unknowns)
                    .child(para(d.vzv_analysis.bottom_line, 10.4, ACCENT_INK)),
            )),
    );

    // 08 October 2026 -------------------------------------------------------
    let mut cons = col().w_full().gap(4.0);
    for c in d.oct_2026.considerations {
        cons = cons.child(bullet(*c, RED));
    }
    let sec08 = case_section(
        "08",
        "October 10, 2026 — half of vision gone",
        col()
            .w_full()
            .gap(6.0)
            .child(para(d.oct_2026.summary, 10.6, PANEL_TEXT))
            .child(
                col()
                    .w_full()
                    .gap(5.0)
                    .padding(8.0)
                    .radius(2.0)
                    .fill(RED.alpha(0.10))
                    .border(1.0, RED.alpha(0.30))
                    .child(txt("WHY \"JUST ANOTHER AURA\" IS NOT ENOUGH", 10.5, 700.0, RED).w_full().wrap())
                    .child(cons),
            ),
    );

    // 09 red flags ----------------------------------------------------------
    let mut rfs = col().w_full().gap(6.0);
    for r in d.red_flags {
        rfs = rfs.child(
            col()
                .w_full()
                .gap(3.0)
                .padding(8.0)
                .radius(2.0)
                .fill(RED.alpha(0.10))
                .border(1.0, RED.alpha(0.28))
                .child(txt(r.sign, 10.6, 650.0, TEXT).w_full().wrap())
                .child(txt(r.action, 10.0, 500.0, RED).w_full().wrap()),
        );
    }
    let sec09 = case_section("09", "Red flags", rfs);

    // 10 open questions -----------------------------------------------------
    let mut qs = col().w_full().gap(6.0);
    for q in d.open_questions {
        qs = qs.child(inset_box(
            col()
                .w_full()
                .gap(3.0)
                .child(row().w_full().gap(6.0).child(txt(q.id, 10.5, 700.0, ACCENT_INK)).child(flex_strong(q.category, 10.5, MUTED)))
                .child(txt(q.question, 10.8, 650.0, TEXT).w_full().wrap())
                .child(para(q.why, 9.9, MUTED)),
        ));
    }
    let sec10 = case_section("10", "Open questions to resolve", qs);

    let footer = row()
        .w_full()
        .justify_between()
        .gap(8.0)
        .flex_wrap()
        .center_y()
        .padding(4.0)
        .child(
            note("OCULUM · educational visualization of a patient narrative · not a diagnosis · 2026", MUTED)
                .grow(1.0)
                .min_w(160.0),
        )
        .child(button("Next: Optics Lab →", false, |s: &mut AppState| s.set_mode(Mode::Optics)));

    let content = col()
        .w_full()
        .gap(8.0)
        .child(hero)
        .child(sec01)
        .child(sec02)
        .child(sec03)
        .child(sec04)
        .child(sec05)
        .child(sec06)
        .child(sec07)
        .child(sec08)
        .child(sec09)
        .child(sec10)
        .child(footer);
    let workspace = col()
        .key("case-scroll")
        .absolute(m.center_x, 8.0)
        .w(cw)
        .h(m.panel_h())
        .scroll(ScrollSpec { stick_bottom: false })
        .child(content);
    el()
        .key("case-workspace")
        .w_full()
        .h_full()
        .fill(BG)
        .child(workspace)
}

/* -------------------------------------------------------------------------- */
/* Right reading guide                                                        */
/* -------------------------------------------------------------------------- */

fn case_right(_s: &AppState, m: &Metrics) -> El {
    if !m.right_open {
        return panel_rail(m.right_rail_x(), 8.0, "Open reading guide", false);
    }
    let d = dossier();
    let mut flags = col().w_full().gap(4.0);
    for r in d.red_flags {
        flags = flags.child(bullet(r.sign, RED));
    }
    let tier_row = |name: &'static str, color: rune::Color, desc: &'static str| {
        row()
            .w_full()
            .gap(6.0)
            .items_start()
            .child(el().w(86.0).child(badge(name, color)))
            .child(flex_para(desc, 10.5, PANEL_TEXT))
    };
    let content = col()
        .w_full()
        .gap(8.0)
        .child(panel_head("CASE DOSSIER", "Reading guide"))
        .child(lead("This dossier separates what is documented, what the patient reports, what is inferred and what is speculative."))
        .child(
            col()
                .w_full()
                .gap(5.0)
                .child(block_title("EVIDENCE TIERS"))
                .child(tier_row("case", GOLD, "directly described in the narrative."))
                .child(tier_row("plausible", BLUE, "fits several features but unproven."))
                .child(tier_row("speculative", PURPLE, "mechanistic hypothesis without data."))
                .child(tier_row("comparator", MUTED, "teaching contrast, not necessarily present.")),
        )
        .child(
            col()
                .w_full()
                .gap(5.0)
                .padding(9.0)
                .radius(2.0)
                .fill(RED.alpha(0.10))
                .border(1.0, RED.alpha(0.28))
                .child(txt("URGENT RED FLAGS", 8.6, 700.0, RED))
                .child(flags),
        )
        .child(note(
            "No raw OCT, OCT-A, FAF, fields, ERG, MRI, CSF or hospital records were available. Nothing here is a diagnosis.",
            GOLD,
        ))
        .child(button("Open Optics Lab →", false, |s: &mut AppState| s.set_mode(Mode::Optics)));
    let _ = evidence_color;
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
        "READING GUIDE",
        Some(badge("evidence tiers", GOLD)),
        Some(false),
        body,
    )
}

pub fn panels(s: &AppState, _cx: &mut Cx<AppState>, m: &Metrics) -> (El, El, El) {
    (case_left(s, m), case_stage(s, m), case_right(s, m))
}
