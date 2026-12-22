//! Flashes tab: an animated, mechanism-level simulation of how the patient's visual flashes are
//! generated — retinal vasospasm, cortical spreading depression (aura comparator), vitreoretinal
//! traction, and occipital TIA/stroke — showing the anatomy, the pathway and the perception.

use oculum_core::{DdxDomain, FlashMechanism, flash_mechanism, flash_mechanisms};
use oculum_vision::{AuraMode, ScenarioId};
use rune::{Color, Cx, El, ScrollSpec, col, el, row};

use crate::raster::{FLASH_H, FLASH_VIEW_H, FLASH_VIEW_W, FLASH_W};
use crate::state::{AppState, Mode};
use crate::theme::*;

fn mech_color(m: &FlashMechanism) -> Color {
    hexc(m.color, ACCENT)
}

fn domain_color(d: DdxDomain) -> Color {
    hexc(d.color(), ACCENT)
}

fn phase_text(mech: usize, t: f32) -> (&'static str, &'static str) {
    let t = t.clamp(0.0, 1.0);
    match mech {
        0 => {
            if t < 0.08 {
                ("1 · Trigger — branch artery constricts", "Blood flow to a patch of inner retina falls. The vessel narrows first, before any visual symptom is generated.")
            } else if t < 0.55 {
                ("2 · Peak — retinal cells fire spontaneously", "Ischaemic ganglion cells depolarise in bursts and send a positive shimmer signal down the optic nerve. A dark negative patch sits at the centre of the firing zone.")
            } else if t < 0.86 {
                ("3 · Signal travels the visual pathway", "The burst leaves the eye through the optic nerve, crosses at the chiasm, relays in the LGN and reaches V1. Because it comes from one eye, the experience is monocular.")
            } else {
                ("4 · Resolution — flow returns", "The vessel relaxes, firing stops and the shimmer fades. A tiny residual scotoma may remain where a few cells were irreversibly injured.")
            }
        }
        1 => {
            if t < 0.14 {
                ("1 · Trigger — cortical spreading depression begins", "A wave of neuronal and glial depolarisation starts in visual cortex (V1). The eyes themselves are normal.")
            } else if t < 0.55 {
                ("2 · Positive border — the scintillating zig-zag", "The depolarisation front marches across V1 at ~2–3 mm/min. Patients see a shimmering, fortification-like zig-zag line that expands slowly across the visual field.")
            } else if t < 0.86 {
                ("3 · Negative scotoma behind the wave", "Cortical suppression follows the wave, leaving a grey/blank area behind the shimmering border. Both eyes are affected on the same side (homonymous).")
            } else {
                ("4 · Resolution over 20–40 minutes", "The wave dies out and vision returns to baseline. Aura does not leave a permanent dense hemianopia; persistence beyond 60 minutes is a red flag.")
            }
        }
        2 => {
            if t < 0.38 {
                ("1 · Trigger — vitreous pulls on peripheral retina", "Mechanical stretch directly depolarises retinal cells. No ischaemia and no cortical wave are needed.")
            } else {
                ("2 · After the flash — pathway returns to quiet", "The mechanically triggered signal follows the normal retinogeniculate pathway and is perceived as a brief arc in the temporal periphery of ONE eye.")
            }
        }
        _ => {
            if t < 0.3 {
                ("1 · Trigger — occipital artery flow fails", "An embolus or thrombus reduces blood flow to the occipital cortex or optic radiation. The retina and optic nerves are normal.")
            } else if t < 0.7 {
                ("2 · Ischaemic cortex cannot respond", "Neurons in the affected V1 territory fail, producing negative field loss in the opposite hemifield of BOTH eyes — no positive shimmer, no zig-zag border.")
            } else {
                ("3 · Homonymous hemianopia — transient (TIA) or lasting (stroke)", "A TIA resolves by definition; without reperfusion the loss persists (infarct). Sudden dense half-vision loss is a stroke emergency until excluded — it is not 'just another aura'.")
            }
        }
    }
}

fn active_step(mech: usize, t: f32) -> usize {
    let t = t.clamp(0.0, 1.0);
    match mech {
        0 => {
            if t < 0.18 { 0 } else if t < 0.45 { 1 } else if t < 0.74 { 2 } else { 4 }
        }
        1 => {
            if t < 0.14 { 0 } else if t < 0.30 { 2 } else if t < 0.68 { 3 } else { 4 }
        }
        2 => {
            if t < 0.38 { 1 } else if t < 0.7 { 2 } else { 4 }
        }
        _ => {
            if t < 0.3 { 0 } else if t < 0.7 { 3 } else { 4 }
        }
    }
}

/* -------------------------------------------------------------------------- */
/* Left mechanism + playback panel                                            */
/* -------------------------------------------------------------------------- */

fn flashes_left(s: &AppState, m: &Metrics) -> El {
    if !m.left_open {
        return panel_rail(m.left_rail_x(), 8.0, "Open flash mechanisms", true);
    }
    let mut mech_list = col().w_full().gap(4.0);
    for (i, mech) in flash_mechanisms().iter().enumerate() {
        let active = s.flash_mech == i;
        let c = mech_color(mech);
        mech_list = mech_list.child(
            col()
                .key(format!("flash-mech-{}", mech.id))
                .role("button")
                .focusable(true)
                .w_full()
                .min_w(0.0)
                .gap(2.0)
                .padding(7.0)
                .radius(2.0)
                .fill(if active { c.alpha(0.09) } else { CARD })
                .border(if active { 1.5 } else { 1.0 }, if active { c.alpha(0.65) } else { BORDER })
                .hover_fill(CARD_HI.alpha(0.5))
                .on_press(move |s: &mut AppState| {
                    s.set_flash_mech(i);
                    s.flash_playing = true;
                    s.phone_sheet = 0;
                })
                .child(
                    row()
                        .w_full()
                        .gap(5.0)
                        .center_y()
                        .child(el().size(6.0, 6.0).radius(1.5).fill(c))
                        .child(txt(mech.short, 11.0, 650.0, if active { TEXT } else { PANEL_TEXT }).grow(1.0).min_w(0.0).wrap())
                        .child(txt(mech.domain.short(), 9.5, 700.0, c)),
                )
                .child(para(mech.trigger, 11.0, MUTED)),
        );
    }
    let info = flash_mechanism(s.flash_mech);
    let (phase_title, phase_desc) = phase_text(s.flash_mech, s.flash_t);
    let body = col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec { stick_bottom: false })
        .padding(8.0)
        .gap(8.0)
        .child(panel_head("FLASH PATHOPHYSIOLOGY", "How a flash is born"))
        .child(para(
            "Pick a mechanism, then play or scrub the simulation. The circuit shows where the abnormal signal starts; the field panel shows what the patient perceives in each eye.",
            11.0,
            MUTED,
        ))
        .child(mech_list)
        .child(rule_line())
        .child(playback(s, "flash-phase", m.left_w - 22.0))
        .child(txt(phase_title, 11.0, 650.0, TEXT).w_full().wrap())
        .child(para(phase_desc, 11.0, MUTED))
        .child(
            col()
                .w_full()
                .gap(4.0)
                .padding(7.0)
                .radius(2.0)
                .fill(GOLD_BG.alpha(0.65))
                .border(1.0, GOLD.alpha(0.25))
                .child(block_title("FROM THE PATIENT'S HISTORY").w_full().wrap())
                .child(para(info.clue, 11.0, PANEL_TEXT)),
        )
        .child(note(
            "Animated teaching model, not a diagnostic recording. It simplifies vessel, retinal and cortical physiology for explanation.",
            MUTED,
        ));
    flat_panel(
        m.left_x(),
        8.0,
        m.left_w,
        m.panel_h(),
        "FLASH MECHANISMS",
        Some(badge(format!("{}", flash_mechanisms().len()), ACCENT)),
        Some(true),
        body,
    )
}

/* -------------------------------------------------------------------------- */
/* Centre workspace                                                           */
/* -------------------------------------------------------------------------- */

fn playback(s: &AppState, key: &'static str, width: f32) -> El {
    let toggle = button(if s.flash_playing { "Pause" } else { "Play" }, s.flash_playing, |s| {
        s.toggle_flash_play();
    });
    let restart = button("Restart", false, |s| {
        s.set_flash_t(0.0);
        s.flash_playing = true;
    });
    col().w_full().gap(6.0)
        .child(row().w_full().gap(6.0)
            .child(toggle.grow(1.0).min_h(36.0))
            .child(restart.grow(1.0).min_h(36.0)))
        .child(slider(
            key, "Simulation phase", s.flash_t, 0.0, 1.0,
            format!("{:.0}%", s.flash_t * 100.0), width,
            |s| s.flash_t, |s, v| s.set_flash_t(v),
        ))
}

fn step_card(idx: usize, label: &'static str, text: &'static str, active: bool, c: Color) -> El {
    col()
        .w_full()
        .min_w(0.0)
        .gap(4.0)
        .padding(8.0)
        .radius(2.0)
        .fill(if active { c.alpha(0.08) } else { INSET })
        .border(if active { 1.5 } else { 1.0 }, if active { c.alpha(0.55) } else { BORDER })
        .child(
            row()
                .w_full()
                .gap(5.0)
                .center_y()
                .child(
                    el()
                        .size(17.0, 17.0)
                        .center()
                        .radius(2.0)
                        .fill(if active { c } else { c.alpha(0.13) })
                        .child(txt(format!("{}", idx + 1), 8.4, 700.0, if active { BG } else { c })),
                )
                .child(txt(label, 8.6, 700.0, if active { c } else { MUTED })),
        )
        .child(para(text, 11.5, PANEL_TEXT))
}

fn flashes_stage(s: &AppState, m: &Metrics) -> El {
    let info = flash_mechanism(s.flash_mech);
    let c = mech_color(info);
    let cw = m.center_w;
    let (phase_title, phase_desc) = phase_text(s.flash_mech, s.flash_t);
    let active = active_step(s.flash_mech, s.flash_t);
    // Keep the rendered aspect ratio exactly (no stretching): clamp the height, then derive the
    // width from it and centre the image.
    let circuit_aspect = FLASH_W as f32 / FLASH_H as f32;
    let circuit_h = ((cw - 20.0).max(160.0) / circuit_aspect).clamp(120.0, 380.0);
    let circuit_w = (circuit_h * circuit_aspect).min((cw - 20.0).max(160.0));
    let circuit_h = circuit_w / circuit_aspect;
    let view_aspect = FLASH_VIEW_W as f32 / FLASH_VIEW_H as f32;
    let view_w = (cw - 20.0).min(560.0).max(160.0);
    let view_h = (view_w / view_aspect).clamp(100.0, 340.0);
    let view_w = view_h * view_aspect;

    let mut circuit = col()
            .w_full()
            .gap(7.0)
            .child(
                row().w_full().justify_center().child(
                    el()
                        .w(circuit_w)
                        .h(circuit_h)
                        .radius(2.0)
                        .clip_rounded(2.0)
                        .fill(STAGE)
                        .border(1.0, BORDER)
                        .pixels(&s.caches.flash_circuit),
                ),
            );
    if m.w < 860.0 {
        circuit = circuit.child(playback(s, "inline-flash-phase", cw - 24.0));
    }
    let circuit_card = section_card(
        if cw < 520.0 { "LIVE CIRCUIT" } else { "LIVE SIMULATION · CIRCUIT & PATHWAY" },
        Some(badge(info.short, c)),
        circuit.child(
                row()
                    .w_full()
                    .gap(6.0)
                    .items_start()
                    .child(el().size(6.0, 6.0).mt(4.5).radius(1.5).fill(c))
                    .child(
                        col()
                            .grow(1.0)
                            .min_w(0.0)
                            .gap(1.0)
                            .child(txt(phase_title, 10.2, 650.0, TEXT).w_full().wrap())
                            .child(para(phase_desc, 11.5, PANEL_TEXT)),
                    ),
            )
            .child(
                row()
                    .w_full()
                    .gap(4.0)
                    .flex_wrap()
                    .child(badge("1 TRIGGER", if active == 0 { c } else { MUTED }))
                    .child(badge("2 RETINA", if active == 1 { c } else { MUTED }))
                    .child(badge("3 PATHWAY", if active == 2 { c } else { MUTED }))
                    .child(badge("4 CORTEX", if active == 3 { c } else { MUTED }))
                    .child(badge("5 PERCEPTION", if active == 4 { c } else { MUTED })),
            ),
    );

    let view_mode_label = match info.id {
        "vasospasm" | "vitreoretinal" => "MONOCULAR · OD WORSE",
        "cortical-csd" => "HOMONYMOUS · RIGHT FIELD",
        _ => "HOMONYMOUS · NEGATIVE LOSS",
    };
    let view_card = section_card(
        if cw < 540.0 { "VISUAL FIELD" } else { "WHAT THE PATIENT SEES · VISUAL-FIELD PERCEPTION" },
        Some(badge(view_mode_label, c)),
        col()
            .w_full()
            .gap(7.0)
            .child(
                row()
                    .w_full()
                    .justify_center()
                    .child(
                        el()
                            .w(view_w)
                            .h(view_h)
                            .radius(2.0)
                            .clip_rounded(2.0)
                            .fill(STAGE)
                            .border(1.0, BORDER)
                            .pixels(&s.caches.flash_view),
                    ),
            )
            .child(para(
                match info.id {
                    "vasospasm" => "Positive shimmer / bright spots appear in ONE eye (OD worse here) for several minutes, while the other eye is unaffected. The centre of the firing zone may be darker — a negative scotoma inside a positive phenomenon.",
                    "cortical-csd" => "A zig-zag scintillating border expands slowly across the SAME half of the visual field in BOTH eyes (homonymous), leaving a grey/blank area behind it. It resolves over 20–40 minutes and does not respect the horizontal meridian.",
                    "vitreoretinal" => "A brief arc or spark appears in the temporal periphery of ONE eye, often with floaters. It is mechanical and short-lived, not a 5–10 minute shimmering attack.",
                    _ => "A dense half-field loss is present in BOTH eyes on the SAME side, with NO positive shimmer or zig-zag border. It persists — a stroke/TIA emergency until excluded.",
                },
                11.5,
                PANEL_TEXT,
            )),
    );

    let step_data: [(&'static str, &'static str); 5] = [
        ("TRIGGER", info.trigger),
        ("RETINA", info.retina_step),
        ("PATHWAY", info.pathway_step),
        ("CORTEX", info.cortex_step),
        ("PERCEPTION", info.perception_step),
    ];
    let mut steps_grid = el().w_full().min_w(0.0).auto_fit_columns(208.0).gap(7.0);
    for (i, (label, text)) in step_data.into_iter().enumerate() {
        steps_grid = steps_grid.child(step_card(i, label, text, active == i, c));
    }
    let steps_card = section_card(
        if cw < 540.0 { "STEP BY STEP" } else { "STEP BY STEP · WHAT HAPPENS AND WHERE" },
        None,
        col()
            .w_full()
            .gap(7.0)
            .child(eyebrow("ANATOMY → PHYSIOLOGY → EXPERIENCE").w_full().wrap())
            .child(para(
                "Read the five cards in order. The highlighted card follows the simulation phase above; the same order is used in the circuit diagram.",
                9.5,
                MUTED,
            ))
            .child(steps_grid),
    );

    let content = col()
        .w_full()
        .gap(8.0)
        .child(circuit_card)
        .child(view_card)
        .child(steps_card)
        .child(
            note(
                "Educational simulation only — schematic anatomy and physiology, not a diagnostic EEG/ERG/angiogram. Visual-field sketches are illustrative. Seek emergency care for sudden vision loss, half-field loss, new flashes with floaters/curtain, or stroke symptoms.",
                MUTED,
            )
            .padding(2.0),
        );
    let workspace = col()
        .key("flashes-scroll")
        .absolute(m.center_x, 8.0)
        .w(cw)
        .h(m.panel_h())
        .scroll(ScrollSpec { stick_bottom: false })
        .child(content);
    el()
        .key("flashes-workspace")
        .w_full()
        .h_full()
        .fill(BG)
        .child(workspace)
}

/* -------------------------------------------------------------------------- */
/* Right mechanism detail                                                     */
/* -------------------------------------------------------------------------- */

fn flashes_right(s: &AppState, m: &Metrics) -> El {
    if !m.right_open {
        return panel_rail(m.right_rail_x(), 8.0, "Open mechanism detail", false);
    }
    let info = flash_mechanism(s.flash_mech);
    let c = mech_color(info);
    let dcol = domain_color(info.domain);
    let mut chain = row().w_full().gap(4.0).flex_wrap();
    for (i, node) in info.pathway.iter().enumerate() {
        if i > 0 {
            chain = chain.child(txt("→", 9.0, 700.0, MUTED));
        }
        chain = chain.child(
            el()
                .h(20.0)
                .px(5.0)
                .center()
                .radius(2.0)
                .fill(if i == 0 && matches!(info.id, "vasospasm" | "vitreoretinal" | "cortical-csd") { c.alpha(0.14) } else { INSET })
                .border(1.0, if i == 0 { c.alpha(0.4) } else { BORDER })
                .child(txt(*node, 8.2, 600.0, PANEL_TEXT)),
        );
    }
    let mut content = col()
        .w_full()
        .gap(8.0)
        .child(panel_head("FLASHES", info.title))
        .child(
            row()
                .w_full()
                .gap(5.0)
                .flex_wrap()
                .child(badge(info.domain.short(), dcol))
                .child(badge("educational simulation", MUTED)),
        )
        .child(
            col()
                .w_full()
                .gap(4.0)
                .padding(8.0)
                .radius(2.0)
                .fill(INSET)
                .border(1.0, BORDER)
                .child(block_title("TRIGGER"))
                .child(para(info.trigger, 10.0, PANEL_TEXT)),
        )
        .child(
            col()
                .w_full()
                .gap(4.0)
                .child(block_title("PATHWAY IT TAKES"))
                .child(chain)
                .child(para(info.pathway_step, 9.8, PANEL_TEXT)),
        )
        .child(
            col()
                .w_full()
                .gap(3.0)
                .child(block_title("WHY IT LOOKS LIKE THAT"))
                .child(para(info.why, 9.8, PANEL_TEXT)),
        )
        .child(
            col()
                .w_full()
                .gap(4.0)
                .padding(8.0)
                .radius(2.0)
                .fill(GOLD_BG.alpha(0.65))
                .border(1.0, GOLD.alpha(0.25))
                .child(block_title("CLUES FROM THE PATIENT"))
                .child(para(info.clue, 9.6, PANEL_TEXT)),
        )
        .child(note(format!("Caveat · {}", info.caveat), MUTED));
    if let Some(sid) = info.scenario {
        let tia = info.tia;
        content = content.child(button("Open related scenario in Vision Lab →", false, move |s: &mut AppState| {
            if let Some(id) = ScenarioId::parse(sid) {
                s.set_scenario(id);
                if id == ScenarioId::MigraineAura {
                    s.set_aura_mode(if tia { AuraMode::Tia } else { AuraMode::Aura });
                }
                s.set_mode(Mode::Vision);
                s.refresh_vision_caches();
            }
        }));
    }
    content = content
        .child(button("Inspect this anatomy in 3D Atlas →", false, move |s: &mut AppState| {
            s.set_mode(Mode::Atlas);
            s.select_structure(Some(info.atlas_structure));
        }))
        .child(button("Compare areas in Differential tree →", false, move |s: &mut AppState| {
            s.set_ddx_domain(info.domain);
            s.set_mode(Mode::Decision);
        }))
        .child(note(
            "The pathway list runs from the generator of the abnormal signal to the visual cortex. Monocular phenomena arise in front of the chiasm (retina / optic nerve); homonymous phenomena arise behind it (optic tract, radiations, cortex). Chiasmal lesions give heteronymous (usually bitemporal) defects.",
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
        Some(badge(info.domain.short(), dcol)),
        Some(false),
        body,
    )
}

pub fn panels(s: &AppState, _cx: &mut Cx<AppState>, m: &Metrics) -> (El, El, El) {
    (flashes_left(s, m), flashes_stage(s, m), flashes_right(s, m))
}
