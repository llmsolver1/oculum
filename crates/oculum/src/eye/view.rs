//! Atlas tab: flat anatomy browser, fitted 3D stage with viewport controls, and a
//! collapsible inspector showing the selected structure and active pathophysiology.

use oculum_core::{SystemId, structure, structures, systems};
use oculum_vision::{MonocularEye, scenarios};
use rune::{
    Color, Cx, Drag, El, LineCap, MagnifyEvent, Phase, ScrollSpec, ShaderSpec, ShaderStatus, Shape,
    Tx, WheelEvent, canvas, col, el, row,
};

use crate::eye::{camera_cfg_for, eye_shader, project_point, section_anchor, section_color, view_anchor};
use crate::state::{
    AppState, CameraPreset, Mode, evidence_color, pupil_radius_for_light, visible_structures,
};
use crate::theme::*;

/// How soon after the last camera input the poll loop checks whether to refine to full quality.
const REFINE_DELAY: std::time::Duration = std::time::Duration::from_millis(60);

fn focus_preset_for(id: &str) -> CameraPreset {
    match id {
        "retina" | "macula" | "fovea" | "optic-disc" | "retinal-arteries"
        | "retinal-veins" => CameraPreset::Fundus,
        "central-retinal-vessels" | "posterior-ciliary-arteries" | "vortex-veins" => CameraPreset::OpticNerve,
        "vitreous" | "rpe" | "choroid" | "ciliary-body" | "zonules" | "aqueous" | "anterior-chamber" | "scleral-spur"
        | "trabecular-meshwork" | "schlemms-canal" | "ciliary-muscle" | "ciliary-processes" | "ora-serrata" | "pars-plana" => CameraPreset::Section,
        "visual-pathway" | "v1" | "optic-chiasm" | "optic-tract" | "lgn" | "optic-radiation" => CameraPreset::Pathway,
        "optic-nerve" | "short-ciliary-nerves" => CameraPreset::OpticNerve,
        "extraocular-muscles" | "orbital-bones" | "lacrimal-gland" | "levator-palpebrae" | "ophthalmic-veins" => CameraPreset::Orbit,
        "cornea" | "tear-film" | "limbus" | "iris" | "pupil" | "lens" => CameraPreset::Anterior,
        _ => CameraPreset::Home,
    }
}

/// Compact variant for the cellular toolbars.
pub(crate) fn stage_btn(
    label: impl Into<String>,
    active: bool,
    on_press: impl Fn(&mut AppState) + 'static,
) -> El {
    control(label, active, 8.8, on_press).px(6.).h(21.0)
}

fn control(
    label: impl Into<String>,
    active: bool,
    size: f32,
    on_press: impl Fn(&mut AppState) + 'static,
) -> El {
    segment_button(label,active,size,on_press)
}

fn instrument(group: El) -> El {
    group
        .padding(8.0)
        .radius(19.0)
        .fill(glass())
        .border(1.0, glass_border())
        .shadow(4.0, 16.0, BG.alpha(0.55))
}

pub(crate) fn flat_bar(content: El) -> El {
    row()
        .gap(3.0)
        .center_y()
        .padding(4.0)
        .radius(15.0)
        .fill(glass())
        .border(1.0, glass_border())
        .shadow(2.0, 10.0, Color::srgb(0x0b1119).alpha(0.24))
        .child(content)
}

/* -------------------------------------------------------------------------- */
/* Left browser                                                               */
/* -------------------------------------------------------------------------- */

pub fn scenario_list(s: &AppState, _for_atlas: bool) -> El {
    let mut list = col().w_full().gap(1.0);
    for sc in scenarios() {
        let active = s.scenario_id == sc.id;
        let id = sc.id;
        let colr = evidence_color(sc.tier);
        let tier = sc.tier.label();
        list = list.child(
            el()
                .key(format!("sc-{}", sc.id.as_str()))
                .role("button")
                .focusable(true)
                .w_full()
                .h(24.0)
                .px(5.0)
                .center_y()
                .gap(6.0)
                .radius(12.0)
                .fill(if active { ACCENT_DIM } else { Color::TRANSPARENT })
                .hover_fill(CARD_HI)
                .child(el().size(6.0, 6.0).radius(3.0).fill(colr))
                .child(
                    txt(
                        sc.short_title,
                        9.8,
                        if active { 650.0 } else { 500.0 },
                        if active { ACCENT_INK } else { PANEL_TEXT },
                    )
                    .grow(1.0)
                    .min_w(0.0),
                )
                .child(txt(tier, 7.6, 600.0, colr.alpha(0.9)))
                .on_press(move |s: &mut AppState| s.set_scenario(id)),
        );
    }
    list
}

fn systems_list(s: &AppState) -> El {
    let mut list = col().w_full().gap(0.0);
    for (idx, sys) in systems().iter().enumerate() {
        let on = s.system_visible[idx];
        let count = structures().iter().filter(|x| x.system == sys.id).count();
        let c = hexc(sys.color, MUTED);
        list = list.child(
            el()
                .key(format!("sys-{}", sys.id.id()))
                .role("button")
                .focusable(true)
                .w_full()
                .h(24.0)
                .px(4.0)
                .center_y()
                .gap(6.0)
                .radius(12.0)
                .fill(Color::TRANSPARENT)
                .hover_fill(CARD_HI)
                .child(el().size(6.0, 6.0).radius(3.0).fill(if on { c } else { DIM }))
                .child(
                    txt(
                        sys.name,
                        9.9,
                        550.0,
                        if on { PANEL_TEXT } else { DIM },
                    )
                    .grow(1.0)
                    .min_w(0.0),
                )
                .child(txt(format!("{count}"), 8.4, 600.0, DIM))
                .child(txt(
                    if on { "◉" } else { "○" },
                    9.6,
                    500.0,
                    if on { ACCENT } else { DIM },
                ))
                .on_press(move |s: &mut AppState| s.toggle_system(idx)),
        );
    }
    list
}

fn structures_list(s: &AppState) -> El {
    let matched = visible_structures(&s.search.text);
    let mut list = col().w_full().gap(0.0);
    for st in matched {
        let selected = s.selected == Some(st.id);
        let sys_on = s.system_visible[st.system as usize];
        let struct_on = !s.hidden.contains(&st.id);
        let id = st.id;
        let dot = hexc(st.color, MUTED);
        let name_color = if !sys_on || !struct_on {
            DIM
        } else if selected {
            ACCENT_INK
        } else {
            PANEL_TEXT
        };
        list = list.child(
            row()
                .key(format!("st-{}", st.id))
                .w_full()
                .min_w(0.0)
                .min_h(32.0)
                .gap(1.0)
                .center_y()
                .radius(16.0)
                .fill(if selected { ACCENT_DIM } else { Color::TRANSPARENT })
                .child(
                    el()
                        .key("vis")
                        .role("button")
                        .focusable(true)
                        .label(format!("Toggle visibility: {}", st.name))
                        .size(28.0, 30.0)
                        .center()
                        .radius(14.0)
                        .hover_fill(CARD_HI)
                        .child(txt(
                            if struct_on { "◉" } else { "○" },
                            9.6,
                            500.0,
                            if struct_on { ACCENT } else { DIM },
                        ))
                        .on_press(move |s: &mut AppState| s.toggle_structure_visibility(id)),
                )
                .child(
                    el()
                        .key("main")
                        .role("button")
                        .focusable(true)
                        .grow(1.0)
                        .min_w(0.0)
                        .min_h(30.0)
                        .pl(2.0)
                        .pr(3.0)
                        .center_y()
                        .gap(5.0)
                        .radius(15.0)
                        .hover_fill(CARD_HI)
                        .child(
                            el()
                                .size(5.0, 5.0)
                                .radius(2.5)
                                .fill(if sys_on && struct_on { dot } else { DIM }),
                        )
                        .child(
                            txt(st.name, 9.8, if selected { 650.0 } else { 500.0 }, name_color)
                                .grow(1.0)
                                .min_w(0.0)
                                .wrap(),
                        )
                        .on_hover_change(move |s: &mut AppState, inside, _| {
                            s.hovered = inside.then_some(id);
                        })
                        .on_press(move |s: &mut AppState| {
                            s.dissect = false;
                            s.system_visible[st.system as usize] = true;
                            s.hidden.retain(|key| *key != id);
                            s.select_structure(Some(id));
                            focus_structure(s, id);
                        }),
                ),
        );
    }
    list
}

/// Focus modes make the inside of the eye (cutaway), the five ocular circulations and the neural pathway
/// one click away instead of hiding them inside a flat toggle list.
fn focus_modes(s: &AppState) -> El {
    let all_standard = s.system_visible == [true; 6];
    let overview = all_standard && s.cutaway < 0.03 && s.explode < 0.03 && s.camera == CameraPreset::Home;
    let guts = all_standard && s.cutaway > 0.15 && s.camera == CameraPreset::Cutaway;
    let blood_vis = [true, true, false, false, true, false];
    let nerves_vis = [false, false, false, false, true, false];
    let blood = s.system_visible == blood_vis && s.camera == CameraPreset::Cutaway;
    let nerves = s.system_visible == nerves_vis && s.camera == CameraPreset::Pathway;
    let mk = |label: &'static str, active: bool, f: fn(&mut AppState)| -> El {
        button(label, active, move |s| {
            s.phone_sheet = 0;
            s.auto_rotate = false;
            s.set_slicer_3d(false);
            f(s);
        }).w_full().h(30.0)
    };
    col()
        .w_full()
        .gap(4.0)
        .child(block_title("SCENES"))
        .child(
            el()
                .w_full()
                .min_w(0.0)
                .auto_fit_columns(92.0)
                .gap(4.0)
                .child(mk("Overview", overview, |s| {
                    s.system_visible = [true; 6];
                    s.hidden.clear();
                    s.isolate = false;
                    s.set_explode(0.0);
                    s.set_cutaway(0.0);
                    s.set_camera(CameraPreset::Home);
                    s.selected = None;
                }))
                .child(mk("Cutaway", guts, |s| {
                    s.system_visible = [true; 6];
                    s.hidden.clear();
                    s.isolate = false;
                    s.set_explode(0.0);
                    s.set_cutaway(0.62);
                    s.set_camera(CameraPreset::Cutaway);
                    s.selected = None;
                }))
                .child(mk("Blood supply", blood, |s| {
                    s.system_visible = [true, true, false, false, true, false];
                    s.hidden.clear();
                    s.isolate = false;
                    s.set_explode(0.0);
                    s.set_cutaway(0.58);
                    s.set_camera(CameraPreset::Cutaway);
                    s.selected = None;
                }))
                .child(mk("Nerves · V1", nerves, |s| {
                    s.system_visible = [false, false, false, false, true, false];
                    s.hidden.clear();
                    s.isolate = false;
                    s.set_explode(0.0);
                    s.set_cutaway(0.0);
                    s.set_camera(CameraPreset::Pathway);
                    s.selected = None;
                })),
        )
}

/// "What goes wrong?" — guided pathophysiology list (same pattern as the Cells view): a click
/// jumps to the view where it is visible and plays the episode with narration.
fn guided_list(s: &AppState) -> El {
    let mut list = col().w_full().gap(2.0);
    for sc in scenarios() {
        let id = sc.id;
        list = list.child(crate::cells::view::list_row(
            sc.short_title,
            sc.tier.label(),
            evidence_color(sc.tier),
            s.scenario_id == id,
            move |s: &mut AppState| {
                s.show_adjust = false;
                s.auto_rotate = false;
                s.set_slicer_3d(false);
                s.set_scenario(id);
            },
        ));
    }
    col().w_full().gap(4.0).child(block_title("CHOOSE A SCENARIO")).child(list)
}

thread_local! {
    /// (scenario id, time bits, aura mode, eye) -> caption, so the frame model is not recomputed
    /// on every view rebuild (drags, hovers).
    static CAPTION_CACHE: std::cell::RefCell<(u64, String)> = const { std::cell::RefCell::new((u64::MAX, String::new())) };
}

fn guided_caption(s: &AppState) -> String {
    let key = (s.scenario_id as u64) << 56 ^ s.scenario_t.to_bits() ^ ((s.aura_mode as u64) << 48) ^ ((s.scenario_eye as u64) << 40);
    if let Some(c) = CAPTION_CACHE.with(|c| {
        let c = c.borrow();
        (c.0 == key).then(|| c.1.clone())
    }) {
        return c;
    }
    let frame = crate::eye::scenario_frame(s);
    CAPTION_CACHE.with(|c| *c.borrow_mut() = (key, frame.caption.clone()));
    frame.caption
}

/// Guided progression bar for the eye view (mirrors the Cells view): scenario, narration of the
/// current moment, Play / Pause / Replay and the episode timeline. "Adjust" swaps in the
/// anatomy sliders.
fn eye_progression_bar(s: &AppState, center_w: f32) -> El {
    let sc = *s.scenario();
    let inner = center_w - 18.0;
    let caption = guided_caption(s);
    let at_end = s.scenario_t >= sc.time.max - 1e-6;
    let playable = sc.time.play_speed > 0.0;
    let play = control(
        if s.scenario_playing { "Pause" } else if at_end { "Replay" } else { "Play" },
        s.scenario_playing,
        10.2,
        |s: &mut AppState| {
            let sc = *s.scenario();
            if s.scenario_t >= sc.time.max - 1e-6 {
                s.set_scenario_t(sc.time.min);
            }
            s.toggle_play();
        },
    ).w(56.0);
    let adjust = control("Adjust", false, 10.2, |s| s.show_adjust = true).w(58.0);
    let mut heading = row().w_full().gap(5.0).center_y()
        .child(txt(sc.short_title, 10.5, 650.0, TEXT).grow(1.0).min_w(0.0).wrap());
    if center_w >= 480.0 {
        heading = heading.child(txt(sc.tier.label(), 9.0, 600.0, evidence_color(sc.tier)));
    }
    if playable {
        heading = heading.child(play);
    }
    // One retina is drawn at a time; the lesions of the two eyes differ.
    if s.camera == CameraPreset::Fundus {
        for (eye, label) in [(MonocularEye::OD, "OD"), (MonocularEye::OS, "OS")] {
            heading = heading.child(
                control(label, s.scenario_eye == eye, 10.2, move |s: &mut AppState| s.set_scenario_eye(eye))
                    .label(eye.label())
                    .w(34.0),
            );
        }
    }
    let mut c = instrument(col())
        .w(center_w)
        .gap(4.0)
        .child(heading.child(adjust))
        .child(scrollable("eye-caption".into(),col().w_full().h(if center_w<480.{52.}else{36.}).scroll(ScrollSpec { stick_bottom: false })
            .child(txt(if caption.is_empty() { sc.summary.to_string() } else { caption }, 10.0, 550.0, ACCENT_INK).w_full().pr(10.).wrap())));
    if playable {
        let (lo, hi) = (sc.time.min as f32, sc.time.max as f32);
        c = c.child(slider(
            "sl-episode",
            "Episode timeline",
            s.scenario_t as f32,
            lo,
            hi,
            s.time_label(),
            inner,
            |s| s.scenario_t as f32,
            |s, v| {
                s.scenario_playing = false;
                s.set_scenario_t(f64::from(v));
            },
        ));
    }
    c
}

pub(crate) fn eye_system(s: &AppState, m: &Metrics) -> El {
    let branch = col().w_full().gap(8.0)
        .child(row().w_full().gap(5.)
            .child(crate::body::tree::node("Whole eye", !s.micro, true, |s| s.set_micro(false)).h(32.).grow(1.).center())
            .child(crate::body::tree::node("Cells", s.micro, true, |s| s.set_micro(true)).h(32.).grow(1.).center()))
        .child(row().gap(5.).flex_wrap()
            .child(crate::body::tree::node("Connections",false,false,|s|crate::body::connections(s,0)))
            .child(crate::body::tree::node("Orbital MRI",false,false,crate::eye::mri::open))
            .child(crate::body::tree::node("Simulation · patient case", false,false, |s| s.set_mode(Mode::Simulation))));
    let mut branch=col().w_full().gap(8.).child(crate::body::tree::level(2,"Eye",branch));
    if !s.micro {
        branch = branch.child(style_switch(s)).child(crate::render_controls(s,m.w));
    } else {
        branch = branch.child(block_title("CELLULAR RETINA"));
    }
    col().w_full().gap(12.0).child(crate::body::system_picker(&s.body))
        .child(branch).child(rule_line())
}

pub(crate) fn atlas_left(s: &AppState, m: &Metrics) -> El {
    if !m.left_open {
        return panel_rail(m.left_rail_x(), 8.0, "Open anatomy browser", true);
    }
    if let Some(i) = s.quiz {
        let questions = crate::state::ATLAS_QUIZ;
        let mut content = col().w_full().padding(14.0).gap(12.0)
            .child(eyebrow(format!("Score  {} / {}", s.quiz_score, questions.len())));
        if let Some(&(target, _, prompt)) = questions.get(i) {
            content = content.child(block_title(format!("QUESTION {} OF {}", i+1, questions.len())))
                .child(lead(prompt)).child(para("Choose a structure on the model.", 10.5, MUTED));
            if let Some(answer) = s.quiz_answer {
                let good = target == answer;
                let st = structure(target).unwrap();
                content = content.child(txt(if good { "Correct" } else { "Review this landmark" }, 12.0, 650.0, if good { GREEN } else { GOLD }))
                    .child(section_title(st.name).w_full().wrap())
                    .child(para(st.description, 10.5, PANEL_TEXT))
                    .child(button("Continue", true, move |s| s.quiz_step(i+1)));
            } else if m.w < 860.0 {
                content = content.child(button("Show model", true, |s| s.phone_sheet = 0).h(34.0));
            }
        } else {
            content = content.child(section_title("Quiz complete")).child(button("Try again", true, |s| s.quiz_step(0)));
        }
        content = content.child(button("Exit quiz", false, |s| s.quiz = None));
        return flat_panel(m.left_x(), 8.0, m.left_w, m.panel_h(), "IDENTIFY", None, None,
            col().w_full().grow(1.0).min_h(0.0).scroll(ScrollSpec { stick_bottom: false }).child(content));
    }
    let browser=crate::body::system_browser(s).child(eye_system(s,m).key("eye-system"));
    let panel=|body|crate::body::systems_panel(s,m.w,m.h,body,None);
    if s.micro {
        return panel(browser.child(crate::cells::view::cell_controls(s).key("cell-controls")));
    }
    let mut body = browser.child(row().gap(5.0).flex_wrap()
            .child(button("Dissect", s.dissect, |s| {
                s.dissect = !s.dissect;
                s.isolate = false;
                s.phone_sheet = 0;
            }))
            .child(button("Quiz", false, |s| s.quiz_step(0)))
            .child(button(if s.sound { "Sound on" } else { "Muted" }, s.sound, |s| {
                s.sound = !s.sound;
                if s.sound { crate::picking::tick(); }
            })));
    if s.dissect {
        body = body.child(para("Click a structure to remove it.", 10.5, GOLD));
    }
    if !s.hidden.is_empty() {
        body = body.child(row().gap(5.0).flex_wrap()
            .child(button(format!("Undo · {}", s.hidden.len()), false, |s| { s.hidden.pop(); }))
            .child(button("Restore all", false, |s| { s.hidden.clear(); s.isolate = false; s.set_all_systems(true); })));
    }
    if !s.search.text.trim().is_empty() {
        body = body.child(structures_list(s));
    }
    body = body.child(button(if s.show_guides { "− Pathologies" } else { "+ Pathologies" }, s.show_guides,
        |s| s.show_guides = !s.show_guides));
    if s.show_guides { body = body.child(guided_list(s)); }
    let body = body
        .child(focus_modes(s))
        .child(rule_line())
        .child(
            col()
                .w_full()
                .gap(2.0)
                .child(
                    row()
                        .w_full()
                        .justify_between()
                        .center_y()
                        .child(block_title("EYE LAYERS"))
                        .child(
                            row()
                                .gap(8.0)
                                .child(
                                    txt("all", 8.6, 600.0, ACCENT_INK)
                                        .role("button")
                                        .focusable(true)
                                        .on_press(|s: &mut AppState| s.set_all_systems(true)),
                                )
                                .child(
                                    txt("none", 8.6, 600.0, MUTED)
                                        .role("button")
                                        .focusable(true)
                                        .on_press(|s: &mut AppState| s.set_all_systems(false)),
                                ),
                        ),
                )
                .child(systems_list(s)),
        )
        .child(rule_line())
        .child(
            col()
                .w_full()
                .gap(2.0)
                .child(block_title(format!(
                    "STRUCTURES · {} / {}",
                    visible_structures(&s.search.text).len(),
                    structures().len()
                )))
                .child(if s.search.text.trim().is_empty() { structures_list(s) } else { el() }),
        )
        .child(note(
            "Right eye · 1 unit = 1 mm · procedural SDF anatomy. Click a structure or its 3D label to inspect it; ◉ toggles visibility.",
            MUTED,
        ));
    panel(body)
}

/* -------------------------------------------------------------------------- */
/* Right inspector                                                            */
/* -------------------------------------------------------------------------- */

fn anatomy_fact_row(k: &'static str, v: &'static str) -> El {
    row()
        .w_full()
        .justify_between()
        .gap(6.0)
        .py(2.5)
        .border_sides([0.0, 0.0, 1.0, 0.0], BORDER.alpha(0.5))
        .child(txt(k, 9.4, 450.0, MUTED))
        .child(txt(v, 9.4, 600.0, PANEL_TEXT))
}

fn focus_structure(s: &mut AppState, id: &str) {
    s.auto_rotate = false;
    s.set_slicer_3d(false);
    s.set_camera(focus_preset_for(id));
    s.phone_sheet = 0;
}

fn structure_card(s: &AppState) -> El {
    let Some(id) = s.selected else {
        return col()
            .w_full()
            .gap(8.0)
            .child(panel_head("INSPECTOR", "Right eye · 24 mm globe"))
            .child(lead("Procedural anatomy generated in millimetres by a signed-distance-field shader running through Rune on WebGPU. Drag the stage to orbit, scroll to zoom, and click any structure or label to inspect it."))
            .child(
                col()
                    .w_full()
                    .gap(2.0)
                    .child(block_title("AT A GLANCE · POPULATION-AVERAGE ADULT EYE"))
                    .child(anatomy_fact_row("Axial length", "≈ 24 mm"))
                    .child(anatomy_fact_row("Cornea / total power", "≈ 43 D / 60 D"))
                    .child(anatomy_fact_row("Lens (relaxed)", "≈ 19 D, biconvex"))
                    .child(anatomy_fact_row("Vitreous cavity", "≈ 4 mL, ~16 mm long"))
                    .child(anatomy_fact_row("Optic nerve", "≈ 3 mm Ø, 45–50 mm"))
                    .child(anatomy_fact_row("Retinal vessels", "CRA/CRV at disc, arcades")),
            )
            .child(
                col()
                    .w_full()
                    .gap(4.0)
                    .child(block_title("TRY THIS"))
                    .child(bullet("Scroll / pinch to zoom in and out; drag to orbit. Use − / + / Fit on the view bar.", ACCENT))
                    .child(bullet("Cutaway slider — carves the globe to expose lens, ciliary body, vitreous cavity, retina and optic nerve.", ACCENT))
                    .child(bullet("Explode slider — separates cornea, iris, lens, ciliary body and zonules along the optical axis.", ACCENT))
                    .child(bullet("Fundus camera — looks from inside the vitreous at disc, macula, fovea and arcuate vessels.", ACCENT))
                    .child(bullet("Light slider — constricts the pupil; accommodation narrows the ciliary ring, slackens the fibres and rounds the lens.", ACCENT))
                    .child(bullet("Ray-traced toggle — heavier real-time reflections and soft shadows; turn off any time with R.", ACCENT)),
            )
            .child(note(
                "Educational visualization only — not a medical device and not a diagnosis.",
                GOLD,
            ));
    };
    let Some(st) = structure(id) else { return col() };
    let sys = st.system.info();
    let hidden = s.hidden.contains(&st.id);
    let dot = hexc(st.color, MUTED);
    let scenario_join = st.scenario_tags.join(" · ");
    let tags_join = st.tags.join(" · ");
    let mut card = col()
        .w_full()
        .gap(8.0)
        .child(
            row()
                .w_full()
                .justify_between()
                .gap(8.0)
                .items_start()
                .child(col().grow(1.0).min_w(0.0).gap(2.0).child(eyebrow(sys.name)).child(section_title(st.name).wrap()))
                .child(el().size(10.0, 10.0).mt(3.0).radius(5.0).fill(dot)),
        )
        .child(row().gap(5.0).flex_wrap()
            .child(button(if s.isolate { "Exit isolation" } else { "Isolate" }, s.isolate,
                |s| { s.dissect = false; s.isolate = !s.isolate; }))
            .child(button(if hidden { "Show" } else { "Hide" }, false, move |s| {
                s.isolate = false;
                s.toggle_structure_visibility(id);
            }))
            .child(button("Focus", false, move |s| focus_structure(s, id))))
        .child(txt(st.dimensions, 9.8, 600.0, ACCENT_INK).w_full().wrap())
        .child(lead(st.description))
        .child(
            col()
                .w_full()
                .gap(4.0)
                .padding(8.0)
                .radius(12.0)
                .fill(INSET)
                .border(1.0, BORDER)
                .child(block_title("CLINICAL RELEVANCE"))
                .child(para(st.clinical, 10.5, PANEL_TEXT)),
        )
        .child(note(format!("Tags · {tags_join}"), MUTED));
    if !scenario_join.is_empty() {
        card = card.child(note(format!("Appears in · {scenario_join}"), BLUE));
    }
    card
}

fn scenario_card(s: &AppState) -> El {
    let sc = s.scenario();
    let colr = evidence_color(sc.tier);
    let mut anatomy_chips = row().w_full().gap(4.0).flex_wrap();
    for a in sc.anatomy {
        let aid = *a;
        if let Some(st) = structure(aid) {
            anatomy_chips = anatomy_chips.child(
                el()
                    .key(format!("anat-{}", aid))
                    .role("button")
                    .focusable(true)
                    .h(21.0)
                    .px(6.0)
                    .center()
                    .radius(11.0)
                    .fill(CARD)
                    .border(1.0, BORDER)
                    .hover_fill(CARD_HI)
                    .hover_border(ACCENT.alpha(0.5))
                    .child(txt(st.name, 9.0, 500.0, PANEL_TEXT))
                    .on_press(move |s: &mut AppState| {
                        s.set_mode(Mode::Atlas);
                        s.select_structure(Some(aid));
                    }),
            );
        }
    }
    let mut legend = col().w_full().gap(2.0);
    for item in sc.legend {
        legend = legend.child(
            row()
                .gap(5.0)
                .center_y()
                .child(el().size(6.0, 6.0).radius(1.0).fill(hexc(item.color, MUTED)))
                .child(flex_para(item.label, 9.2, PANEL_TEXT)),
        );
    }
    let mut caveats = col().w_full().gap(4.0);
    for c in sc.caveats {
        caveats = caveats.child(bullet(*c, GOLD));
    }
    let mut tests = col().w_full().gap(4.0);
    for t in sc.next_tests {
        tests = tests.child(bullet(*t, ACCENT));
    }
    let mut card = col()
        .w_full()
        .gap(8.0)
        .child(
            col()
                .w_full()
                .gap(3.0)
                .child(
                    row()
                        .w_full()
                        .justify_between()
                        .gap(6.0)
                        .center_y()
                        .child(eyebrow("ACTIVE PATHOPHYSIOLOGY"))
                        .child(badge(sc.tier.label(), colr)),
                )
                .child(txt(sc.title, 14.0, 650.0, TEXT).w_full().wrap()),
        )
        .child(lead(sc.summary))
        .child(
            col()
                .w_full()
                .gap(3.0)
                .child(block_title("MECHANISM · HOW THE FIELD CHANGES"))
                .child(para(sc.mechanism, 10.6, PANEL_TEXT)),
        )
        .child(
            col()
                .w_full()
                .gap(4.0)
                .child(block_title("ANATOMY INVOLVED"))
                .child(anatomy_chips),
        )
        .child(col().w_full().gap(3.0).child(block_title("MODEL LEGEND")).child(legend))
        .child(
            col()
                .w_full()
                .gap(4.0)
                .padding(8.0)
                .radius(12.0)
                .fill(GOLD_BG.alpha(0.7))
                .border(1.0, GOLD.alpha(0.25))
                .child(block_title("CAVEATS & UNCERTAINTY"))
                .child(caveats),
        );
    if !sc.next_tests.is_empty() {
        card = card
            .child(col().w_full().gap(4.0).child(block_title("WHAT WOULD TEST IT")).child(tests));
    }
    card = card
        .child(note(
            format!(
                "Evidence tier: {} · deterministic field engine · educational model, not a diagnosis.",
                sc.tier.label()
            ),
            colr,
        ))
        .child(
            el()
                .role("button")
                .focusable(true)
                .w_full()
                .h(25.0)
                .center()
                .radius(13.0)
                .fill(CARD_HI)
                .border(1.0, ACCENT.alpha(0.35))
                .hover_fill(ACCENT_DIM)
                .child(txt("Open in Vision Lab →", 9.8, 650.0, ACCENT_INK))
                .on_press(|s: &mut AppState| s.set_mode(Mode::Vision)),
        );
    card
}

fn atlas_right(s: &AppState, m: &Metrics) -> El {
    if !m.right_open {
        return panel_rail(m.right_rail_x(), 8.0, "Open inspector", false);
    }
    let body = col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec { stick_bottom: false })
        .padding(10.0)
        .gap(10.0);
    // Like the Cells inspector: the active pathophysiology leads; a selected structure comes first.
    let body = body.key(format!("details-{}", s.selected.unwrap_or("guide")));
    let body = if s.selected.is_some() {
        body.child(structure_card(s)).child(rule_line()).child(scenario_card(s))
    } else {
        body.child(scenario_card(s)).child(rule_line()).child(structure_card(s))
    };
    let badge_el = if let Some(id) = s.selected {
        structure(id)
            .map(|st| badge(st.system.short(), ACCENT))
            .unwrap_or_else(|| badge("EYE", ACCENT))
    } else {
        badge("EYE", ACCENT)
    };
    flat_panel(
        m.right_x(),
        8.0,
        m.right_w,
        m.panel_h(),
        "INSPECTOR",
        Some(badge_el),
        Some(false),
        body,
    )
}

/* -------------------------------------------------------------------------- */
/* Stage overlays: viewport controls, labels, instruments                     */
/* -------------------------------------------------------------------------- */

/// Style: Realistic (default) · Textbook · Engraving — applies to 2D and 3D.
pub(crate) fn style_switch(s: &AppState) -> El {
    let mut r = row().w_full().gap(CONTROL_GAP).flex_wrap();
    for st in crate::state::RenderStyle::ALL {
        r = r.child(
            control(st.label(), s.style == st, 9.5, move |s| s.style = st)
                .label(format!("Style: {}", st.label()))
                .grow(1.0),
        );
    }
    r
}

/// Segmented 2D / 3D switch (first control in the camera bar).
pub(crate) fn dim_switch(s: &AppState) -> El {
    let two_d = if s.micro { s.cell_2d } else { s.camera == CameraPreset::Section };
    let seg = |label: &'static str, active: bool, to_2d: bool| -> El {
        control(label, active, 11.0, move |s| {
            s.phone_sheet = 0;
            if to_2d { s.auto_rotate = false; }
            s.set_dimension_2d(to_2d);
        })
        .label(if to_2d { "2D section view" } else { "3D view" })
        .size(43.0, 32.0)
    };
    segmented()
        .child(seg("3D", !two_d, false))
        .child(seg("2D", two_d, true))
}

const CAMERA_ROW: f32 = 31.0;

fn camera_columns(width: f32) -> usize {
    if width < 604.0 { 4 } else { 8 }
}

fn camera_bar(s: &AppState, width: f32) -> El {
    let cols = camera_columns(width);
    let width = width.min(740.0);
    let cell = (width - 8.0 + CONTROL_GAP) / cols as f32 - CONTROL_GAP;
    let mut grid = instrument(col()).key("eye-cameras").w(width).padding(3.0).gap(3.0);
    for presets in CameraPreset::ALL.chunks(cols) {
        let mut line = row().gap(CONTROL_GAP);
        for &preset in presets {
            line = line.child(control(preset.label(), s.camera == preset, 10.1, move |s| {
                s.set_slicer_3d(false);
                s.auto_rotate = false;
                s.set_camera(preset);
            }).w(cell).px(1.0).h(CAMERA_ROW - 6.0));
        }
        grid = grid.child(line);
    }
    grid
}

fn view_bar(s: &AppState, center_w: f32) -> El {
    let fundus = s.camera == CameraPreset::Fundus;
    let compact = center_w < 460.0;
    let size = if compact { 9.8 } else { 10.6 };
    let pad = if compact { 4.0 } else { 8.0 };
    let mut r = instrument(row()).key("eye-tools").padding(3.0)
        .gap(if compact { 4.0 } else { CONTROL_GAP }).center_y()
        .child(control("Labels", s.labels, size, AppState::toggle_labels).px(pad));
    if !fundus && s.camera != CameraPreset::Section {
        r = r.child(control("Rotate", s.auto_rotate, size, |s| s.auto_rotate = !s.auto_rotate).px(pad))
            .child(control("Slicer", s.slicer_3d, size, |s| {
                s.auto_rotate = false;
                s.set_slicer_3d(!s.slicer_3d);
            }).px(pad));
    }
    if center_w >= 420.0 && s.selected.is_some() {
        r = r.child(control("Isolate", s.isolate, size, |s| {
            s.dissect = false;
            s.isolate = !s.isolate;
        }).px(pad));
    }
    if !fundus {
        r = r.child(control("Pan", s.pan_mode, size, |s| s.pan_mode = !s.pan_mode).px(pad));
    }
    r = r.child(control("−", false, 14.0, |s| s.zoom_by(1.0 / 1.18)).label("Zoom out").w(30.0));
    if center_w >= 360.0 {
        r = r.child(txt(format!("{:.0}%", s.zoom * 100.0), 10.0, 650.0, TEXT)
            .w(38.0).align(rune::Align::Center));
    }
    r = r.child(control("+", false, 14.0, |s| s.zoom_by(1.18)).label("Zoom in").w(30.0))
        .child(control("Fit", false, size, |s| {
            s.reset_zoom();
            if s.camera == CameraPreset::Fundus {
                s.orbit_yaw = 0.0;
                s.orbit_pitch = 0.0;
            }
        }).size(34.0, 30.0));
    if center_w >= 620.0 {
        r = r.child(txt(format!("{} · {}", s.quality.label(),
            if s.ray_tracing { "ray-traced" } else { "realtime" }), 9.8, 600.0, PANEL_TEXT).px(8.0));
    }
    if !s.left_open && center_w >= 860.0 {
        r = r.child(style_switch(s).w(252.0));
    }
    r
}

/// Vertical slice scroll bar on the right edge of the 2D image (MRI viewer style): top = maximum
/// offset (superior / temporal / anterior), bottom = minimum. Drag or click the track; the mouse
/// wheel over the bar steps through slices.
pub(crate) fn slice_scrollbar(s: &AppState, x: f32, y: f32, h: f32) -> El {
    let (lo, hi) = s.slice_plane.range();
    let h = h.max(60.0);
    let track_h = h - 24.0;
    let u = ((s.slice_offset - lo) / (hi - lo)).clamp(0.0, 1.0);
    let knob_h = 26.0;
    let knob_y = 12.0 + (1.0 - u) * (track_h - knob_h);
    let (top, bottom) = match s.slice_plane {
        crate::state::SlicePlane::Axial => ("SUP", "INF"),
        crate::state::SlicePlane::Sagittal => ("TEMP", "NAS"),
        crate::state::SlicePlane::Coronal => ("ANT", "POST"),
    };
    let set_from_y = move |s: &mut AppState, py: f32, ph: f32| {
        let (lo, hi) = s.slice_plane.range();
        let t = ((py - 12.0 - knob_h * 0.5) / (ph - 24.0 - knob_h).max(1.0)).clamp(0.0, 1.0);
        s.set_slice_offset(hi - t * (hi - lo));
    };
    let mut ticks = Shape::new();
    for i in 0..=10 {
        let ty = 12.0 + knob_h * 0.5 + i as f32 / 10.0 * (track_h - knob_h);
        ticks = ticks.line([2.0, ty], [if i % 5 == 0 { 7.0 } else { 5.0 }, ty], 1.0, LineCap::Butt, Color::srgb(0x8796a6));
    }
    let zero_t = ((hi - s.slice_plane.default_offset()) / (hi - lo)).clamp(0.0, 1.0);
    let zero_y = 12.0 + knob_h * 0.5 + zero_t * (track_h - knob_h);
    ticks = ticks.line([1.0, zero_y], [20.0, zero_y], 1.4, LineCap::Round, ACCENT_INK);
    el()
        .key("slice-scrollbar")
        .role("slider")
        .label("Slice position")
        .range_value(f64::from(s.slice_offset), f64::from(lo), f64::from(hi))
        .range_step(0.01)
        .a11y_value(s.slice_plane.describe(s.slice_offset))
        .focusable(true)
        .absolute(x, y)
        .w(28.0)
        .h(h)
        .radius(14.0)
        .fill(glass())
        .border(1.0, glass_border())
        .child(txt(top, 7.4, 700.0, TEXT).absolute(0.0, 2.0).w(26.0).align(rune::Align::Center))
        .child(txt(bottom, 7.4, 700.0, TEXT).absolute(0.0, h - 12.0).w(26.0).align(rune::Align::Center))
        .child(canvas(ticks).absolute(3.0, 0.0).size(20.0, h))
        .child(el().absolute(12.0, 12.0).w(3.0).h(track_h).radius(1.5).fill(BORDER_HI))
        .child(
            el()
                .absolute(7.0, knob_y)
                .w(14.0)
                .h(knob_h)
                .radius(7.0)
                .fill(ACCENT)
                .border(1.0, ACCENT_INK),
        )
        .on_step(move |s: &mut AppState, steps: i32, _| {
            let v = s.slice_offset + steps as f32 * 0.01;
            s.set_slice_offset(v);
        })
        .on_set_value(|s: &mut AppState, value, _| s.set_slice_offset(value as f32))
        .on_drag(move |s: &mut AppState, d: &mut Drag, tx: &mut Tx| {
            match d.phase {
                Phase::Down => {
                    d.data = s.slice_offset;
                    if !d.press_mods().shift { set_from_y(s, d.y, d.h); }
                }
                Phase::Move if d.press_mods().shift => s.set_slice_offset(d.data - d.dy * 0.01),
                Phase::Move => set_from_y(s, d.y, d.h),
                Phase::Up if d.cancelled() => s.set_slice_offset(d.data),
                Phase::Up => {}
            }
            s.mark_slider();
            tx.instant();
            tx.wake_after(REFINE_DELAY);
        })
        .on_wheel(|s: &mut AppState, ev: WheelEvent, tx: &mut Tx| {
            // Two-finger touch pan reports as a touch wheel on whatever is under the midpoint.
            if ev.touch {
                return false;
            }
            let raw = if ev.dy.abs() > 0.01 { ev.dy } else { ev.dx };
            let steps = if let Some(t) = ev.ticks { t } else if ev.precise { raw * 0.02 } else { raw.signum() };
            if steps.abs() < 1e-4 {
                return false;
            }
            let v = s.slice_offset + steps * 0.05;
            s.set_slice_offset(v);
            s.mark_slider();
            tx.instant();
            tx.wake_after(REFINE_DELAY);
            true
        })
}

fn ring_pts(cx: f32, cy: f32, rx: f32, ry: f32, a0: f32, a1: f32, n: usize) -> Vec<[f32; 2]> {
    (0..=n)
        .map(|i| {
            let a = a0 + (a1 - a0) * i as f32 / n as f32;
            [cx + a.cos() * rx, cy + a.sin() * ry]
        })
        .collect()
}

/// Miniature eye for the slice localizer: anterior is on the left (cornea), posterior on the
/// right (optic nerve). `top` = top view (nerve exits nasally, drawn below centre).
pub(crate) fn eye_localizer(w: f32, h: f32, cx: f32, cy: f32, sc: f32, top: bool) -> Shape {
    use std::f32::consts::PI;
    let ink = Color::srgb(0x3b4654);
    let mut sh = Shape::new().rounded_rect([0.0, 0.0, w, h], 3.0, Color::srgb(0xf1e6c8));
    // Orbital fat background hint + extraocular muscles (straps above / below the globe).
    let m_off = 12.6 * sc;
    for sgn in [-1.0_f32, 1.0] {
        let y0 = cy + sgn * m_off;
        let pts = vec![
            [cx - 6.0 * sc, y0 - sgn * 1.2 * sc],
            [cx + 2.0 * sc, y0 + sgn * 0.6 * sc],
            [w - 2.0, cy + sgn * 4.0 * sc],
            [w - 2.0, cy + sgn * 2.4 * sc],
            [cx + 2.0 * sc, y0 - sgn * 0.9 * sc],
            [cx - 6.0 * sc, y0 - sgn * 2.2 * sc],
        ];
        sh = sh.fill(pts, Color::srgb(0xd9776f));
    }
    // Optic nerve with sheath.
    let ny = if top { cy + 3.4 * sc } else { cy - 0.3 * sc };
    sh = sh.fill(
        vec![[cx + 10.5 * sc, ny - 1.7 * sc], [w - 2.0, ny - 1.5 * sc], [w - 2.0, ny + 1.9 * sc], [cx + 10.5 * sc, ny + 1.7 * sc]],
        Color::srgb(0xf2dfa6),
    );
    sh = sh.stroke(vec![[cx + 10.5 * sc, ny - 1.7 * sc], [w - 2.0, ny - 1.5 * sc]], 0.8, ink);
    sh = sh.stroke(vec![[cx + 10.5 * sc, ny + 1.7 * sc], [w - 2.0, ny + 1.9 * sc]], 0.8, ink);
    // Globe: sclera (white), choroid (dark red) and retina (pink) lining the posterior 2/3.
    sh = sh.fill(ring_pts(cx, cy, 11.9 * sc, 11.9 * sc, 0.0, 2.0 * PI, 64), Color::srgb(0xf4f1ea));
    sh = sh.stroke(ring_pts(cx, cy, 11.9 * sc, 11.9 * sc, -2.35, 2.35, 48), 1.1, ink);
    sh = sh.stroke(ring_pts(cx, cy, 11.2 * sc, 11.2 * sc, -2.25, 2.25, 48), 1.4, Color::srgb(0x7a2a24));
    sh = sh.stroke(ring_pts(cx, cy, 10.7 * sc, 10.7 * sc, -2.2, 2.2, 48), 1.0, Color::srgb(0xe99a86));
    sh = sh.fill(ring_pts(cx, cy, 10.4 * sc, 10.4 * sc, 0.0, 2.0 * PI, 48), Color::srgb(0xf8f6f0));
    // Cornea (clear dome, anterior = left) and anterior chamber.
    let front = oculum_optics::FrontEye::of_view(0.0, 1.6);
    let profile = |z: &dyn Fn(f64) -> f64, r: f64| -> Vec<[f32; 2]> {
        (-12..=12)
            .map(|i| r * (f64::from(i) * PI as f64 / 24.0).sin())
            .map(|y| [cx - z(y.abs()) as f32 * sc, cy + y as f32 * sc])
            .collect()
    };
    let cornea = profile(&|r| front.cornea_z(r, true), 5.9);
    sh = sh.fill(cornea.clone(), Color::srgb(0xd6ecf7)).stroke(cornea, 1.1, Color::srgb(0x4a7fa0));
    // Iris (brown bars) and lens (biconvex).
    let mut lens = profile(&|r| front.lens.surface_z(r, true), front.lens.equator_radius);
    lens.extend(profile(&|r| front.lens.surface_z(r, false), front.lens.equator_radius).into_iter().rev());
    sh = sh.fill(lens.clone(), Color::srgb(0xb9d3ee)).stroke(lens, 0.8, Color::srgb(0x4a6f9a));
    let [inner, outer] = [front.iris.pupil_radius, oculum_optics::front::IRIS_ROOT[0]];
    for sgn in [-1.0_f32, 1.0] {
        let at = |r: f64| [cx - (front.iris.back_z(r) + 0.2) as f32 * sc, cy + sgn * r as f32 * sc];
        sh = sh.line(at(inner), at(outer), 1.8, LineCap::Butt, Color::srgb(0x7a4a24));
    }
    // Ciliary body.
    for sgn in [-1.0_f32, 1.0] {
        sh = sh.fill(ring_pts(cx - 8.0 * sc, cy + sgn * 5.6 * sc, 0.9 * sc, 0.7 * sc, 0.0, 2.0 * PI, 12), Color::srgb(0x8c3833));
    }
    // Fovea marker (posterior pole) and optic disc.
    sh = sh.fill(ring_pts(cx + 10.6 * sc, cy, 0.7 * sc, 0.7 * sc, 0.0, 2.0 * PI, 10), Color::srgb(0xe2a23a));
    sh
}

/// 2D controls: cutting plane, MRI-style slice position, and a localizer (right) that shows where
/// the current slice cuts the eye in the orthogonal view.
fn section_bar(s: &AppState, center_w: f32) -> El {
    use crate::state::SlicePlane;
    let loc_w = 132.0;
    let loc_h = 62.0;
    let inner = (center_w - 18.0 - if center_w<520.{0.}else{loc_w+12.}).max(120.0);
    let mut planes = row().w(inner).gap(3.0).center_y();
    for p in SlicePlane::ALL {
        planes = planes.child(control(p.label(), s.slice_plane == p, 10.1, move |s| s.set_slice_plane(p)));
    }
    planes = planes.child(control("Reset", false, 10.1, |s: &mut AppState| {
        s.reset_zoom();
        s.set_slice_plane(s.slice_plane);
    }));
    if s.camera != CameraPreset::Section {
        planes = planes.child(control("Flip", s.slicer_flip, 10.1, |s: &mut AppState| {
                s.slicer_flip = !s.slicer_flip;
                s.aim_at_slicer();
            }).label("Flip cut side"));
    }
    let (lo, hi) = s.slice_plane.range();
    let pos = stepped_slider(
        "sl-slice", "Slice position", s.slice_offset, lo, hi, s.slice_plane.describe(s.slice_offset), inner,0.01,
        |s| s.slice_offset, |s, v| s.set_slice_offset(v),
    );
    let orient = match s.slice_plane {
        SlicePlane::Axial => "Anterior ← → posterior · temporal ↑",
        SlicePlane::Sagittal => "Anterior ← → posterior · superior ↑",
        SlicePlane::Coronal => "Temporal ← → nasal · superior ↑",
    };
    let left = col()
        .w(inner)
        .gap(4.0)
        .child(planes)
        .child(pos)
        .child(
            txt(
                if s.camera == CameraPreset::Section {
                    orient
                } else {
                    "Drag the right slider to move the cut"
                },
                9.6,
                500.0,
                PANEL_TEXT,
            )
            .w_full()
            .wrap()
            .pb(2.0),
        );
    // Localizer: a small anatomical drawing of the eye in the orthogonal view (side view for
    // axial / coronal slices, top view for sagittal) with the current slice as a teal line.
    let sc = 1.75; // px per mm
    let cx = loc_w * 0.56;
    let cy = loc_h * 0.5;
    let shape = eye_localizer(loc_w, loc_h, cx, cy, sc, s.slice_plane == SlicePlane::Sagittal);
    let teal = Color::srgb(0x0f8f8a);
    let shape = match s.slice_plane {
        SlicePlane::Axial | SlicePlane::Sagittal => {
            let y = cy - s.slice_offset * sc;
            shape
                .line([3.0, y], [loc_w - 3.0, y], 3.4, LineCap::Round, Color::WHITE.alpha(0.8))
                .line([3.0, y], [loc_w - 3.0, y], 1.8, LineCap::Round, teal)
        }
        SlicePlane::Coronal => {
            let x = cx - s.slice_offset * sc;
            shape
                .line([x, 3.0], [x, loc_h - 3.0], 3.4, LineCap::Round, Color::WHITE.alpha(0.8))
                .line([x, 3.0], [x, loc_h - 3.0], 1.8, LineCap::Round, teal)
        }
    };
    let loc_caption = match s.slice_plane {
        SlicePlane::Axial | SlicePlane::Coronal => "Localizer · side view",
        SlicePlane::Sagittal => "Localizer · top view",
    };
    let localizer = col()
        .w(loc_w)
        .gap(2.0)
        .child(txt(loc_caption, 9.4, 650.0, PANEL_TEXT))
        .child(canvas(shape).key("slice-localizer").size(loc_w, loc_h).border(1.0, BORDER).radius(12.0));
    let bar = instrument(row())
        .w(center_w)
        .gap(12.0)
        .items_start()
        .child(left);
    if center_w >= 520.0 { bar.child(localizer) } else { bar }
}

fn sliders_bar(s: &AppState, center_w: f32) -> El {
    let cols = slider_columns(center_w);
    let sw = slider_width(center_w - 18.0, cols);
    let mut content = instrument(col()).w(center_w).gap(5.0);
    let cut = slider(
        "sl-cut", "Cutaway", s.cutaway, 0.0, 1.0, format!("{:.0}%", s.cutaway * 100.0), sw,
        |s| s.cutaway, |s, v| s.set_cutaway(v),
    );
    let exp = slider(
        "sl-exp", "Explode", s.explode, 0.0, 1.0, format!("{:.0}%", s.explode * 100.0), sw,
        |s| s.explode, |s, v| s.set_explode(v),
    );
    let light = slider(
        "sl-light", "Light · pupil", s.light, 0.0, 1.0, format!("{:.0}%", s.light * 100.0), sw,
        |s| s.light, |s, v| s.set_light(v),
    );
    let acc = slider(
        "sl-acc", "Accommodation", s.accommodation, 0.0, 1.0, format!("{:.0}%", s.accommodation * 100.0), sw,
        |s| s.accommodation, |s, v| s.set_accommodation(v),
    );
    let flow = slider(
        "sl-flow", "Blood flow pulse", s.flow, 0.0, 1.0, format!("{:.0}%", s.flow * 100.0), sw,
        |s| s.flow, |s, v| s.set_flow(v),
    );
    let done = row().w(sw).center_y().justify_between()
        .child(txt(format!("Pupil\n{:.1} mm", 2.0 * pupil_radius_for_light(s.light)), 10.0, 600.0, PANEL_TEXT))
        .child(control("Done", true, 10.4, |s| s.show_adjust = false).w(56.0));
    let mut controls = [cut, exp, light, acc, flow, done].into_iter();
    for _ in 0..6 / cols {
        let mut line = row().w_full().gap(12.0).justify_center().center_y();
        for control in controls.by_ref().take(cols) {
            line = line.child(control);
        }
        content = content.child(line);
    }
    content
}

fn slider_columns(width: f32) -> usize {
    if width >= 900.0 { 6 } else if width >= 450.0 { 3 } else { 2 }
}

fn labels_overlay(s: &AppState, w: f32, h: f32, aspect: f32) -> El {
    let mut layer = el().key("atlas-labels").absolute(0.0, 0.0).w(w).h(h);
    if !s.labels || h < 64.0 || w < 220.0 {
        return layer;
    }
    let fundus = s.camera == CameraPreset::Fundus;
    let (x_min, x_max) = (4.0, w - 4.0);
    let (y_min, y_max) = (5.0, h - 5.0);
    let vascular_focus = s.system_visible == [true, true, false, false, true, false];
    let cfg = camera_cfg_for(s);
    let pathway_view = (cfg.view_mode - 2.0).abs() < 0.5;
    let section = cfg.view_mode > 2.5;
    // Plane description of the 3D slicer in section terms (for anchors on the cut face).
    let slicer_cfg = crate::eye::section_cfg_for(s);
    let front = crate::eye::front_eye(s);
    let cam_dir = [
        cfg.yaw.sin() * cfg.pitch.cos(),
        cfg.pitch.sin(),
        cfg.yaw.cos() * cfg.pitch.cos(),
    ];
    let mut candidates: Vec<&'static oculum_core::AnatomyStructure> = structures().iter().collect();
    candidates.sort_by_key(|st| (s.selected != Some(st.id), s.hovered != Some(st.id), st.label_priority));
    // (anchor x, anchor y, structure)
    let mut anchors: Vec<(f32, f32, &'static oculum_core::AnatomyStructure)> = Vec::new();
    for st in candidates {
        if !s.structure_visible(st.id) {
            continue;
        }
        let always = s.selected == Some(st.id) || s.hovered == Some(st.id);
        // The bony orbit and the orbital adnexa are only drawn in the Orbit preset.
        if crate::eye::orbit_only(st.id) && s.camera != CameraPreset::Orbit {
            continue;
        }
        if !section && !fundus && vascular_focus && st.system != SystemId::Vascular && st.id != "optic-nerve" && !always {
            continue;
        }
        let wanted = if section || fundus {
            true
        } else if pathway_view {
            matches!(st.id, "optic-nerve" | "optic-chiasm" | "optic-tract" | "lgn" | "optic-radiation" | "v1")
        } else if s.camera == CameraPreset::Orbit && !s.slicer_3d {
            // Orbit dissection: label the orbital contents rather than the front of the eye.
            matches!(
                st.id,
                "orbital-bones" | "extraocular-muscles" | "levator-palpebrae" | "lacrimal-gland" | "ophthalmic-veins"
                    | "optic-nerve" | "sclera" | "cornea"
            )
        } else if vascular_focus {
            true
        } else {
            st.label_priority <= 27
        };
        if !wanted && !always {
            continue;
        }
        // With the 3D slicer on, prefer an anchor on the cut face (same as the 2D section).
        let cap_anchor = if s.slicer_3d && !section { section_anchor(st.id, &slicer_cfg, &front) } else { None };
        let Some(anchor) = cap_anchor.or_else(|| view_anchor(st.id, &cfg, s.explode, &front)) else { continue };
        if s.slicer_3d && !section && cap_anchor.is_none() {
            let c = match s.slice_plane {
                crate::state::SlicePlane::Axial => anchor[1],
                crate::state::SlicePlane::Sagittal => anchor[0],
                crate::state::SlicePlane::Coronal => anchor[2],
            };
            let removed = (c - s.slice_offset) * if s.slicer_flip { -1.0 } else { 1.0 } > 0.0;
            if removed && !always {
                continue;
            }
        }
        // Internal structures are only labelled when something actually reveals them (cutaway,
        // explode, slicer cut face, hidden sclera) — otherwise their leader would land on the
        // outside of the globe.
        let deep = matches!(
            st.id,
            "ciliary-body" | "zonules" | "vitreous" | "retina" | "macula" | "fovea" | "rpe" | "choroid" | "optic-disc"
                | "retinal-arteries" | "retinal-veins" | "aqueous" | "anterior-chamber" | "scleral-spur"
                | "trabecular-meshwork" | "schlemms-canal" | "ciliary-muscle" | "ciliary-processes" | "ora-serrata" | "pars-plana"
        );
        let revealed = s.cutaway > 0.1 || s.explode > 0.1 || !s.structure_visible("sclera") || s.isolate_active();
        if deep && !section && !fundus && !pathway_view && cap_anchor.is_none() && !revealed && !always {
            continue;
        }
        if !pathway_view && !section && !fundus && cap_anchor.is_none() {
            let l = (anchor[0] * anchor[0] + anchor[1] * anchor[1] + anchor[2] * anchor[2]).sqrt().max(1e-3);
            let facing = (anchor[0] * cam_dir[0] + anchor[1] * cam_dir[1] + anchor[2] * cam_dir[2]) / l;
            // The bony orbit surrounds the globe, so its anchor need not face the camera.
            let facing_min = if (vascular_focus && st.system == SystemId::Vascular) || st.id == "orbital-bones" { -1.0 } else { 0.16 };
            if facing < facing_min && !always {
                continue;
            }
        }
        let Some((ax, ay)) = project_point(&cfg, aspect, anchor, w, h) else { continue };
        let ax = if crate::eye::fundus_mirrored(s) { w - ax } else { ax };
        if ax < x_min || ax > x_max || ay < y_min || ay > y_max {
            continue;
        }
        anchors.push((ax, ay, st));
    }

    // Place chips in two textbook columns (left / right margins of the centre column), each
    // sorted by anchor height, so leader lines keep the same vertical order as their anchors and
    // never cross each other or run over another label. Each side holds at most `per_side`.
    let compact = w < 500.0;
    let limit = ((w * 0.4 - 28.0) / 6.4).floor() as usize;
    let chip_name = |st: &oculum_core::AnatomyStructure| {
        if st.name.chars().count() <= limit { return st.name; }
        match st.id {
            "limbus" => "Limbus",
            "lens" => "Lens",
            "zonules" => "Zonules",
            "trabecular-meshwork" => "Meshwork",
            "ciliary-processes" => "Processes",
            "vitreous" => "Vitreous",
            "aqueous" => "Aqueous",
            "fovea" => "Fovea",
            "rpe" => "RPE",
            "choroid" => "Choroid",
            "optic-nerve" => "Optic nerve",
            "optic-radiation" => "Optic radiation",
            "extraocular-muscles" => "Eye muscles",
            "levator-palpebrae" => "Levator",
            "lgn" => "LGN",
            "v1" => "V1",
            _ => st.name,
        }
    };
    let chip_w = |st: &oculum_core::AnatomyStructure| chip_name(st).chars().count().min(limit) as f32 * 6.4 + 28.0;
    let row_h = 28.0;
    let capacity = ((y_max - y_min) / row_h) as usize;
    let per_side = capacity.min(if compact { 2 } else if section { 10 } else { 5 });
    let mid = if anchors.is_empty() {
        w * 0.5
    } else {
        let (lo, hi) = anchors.iter().fold((f32::MAX, f32::MIN), |(lo, hi), a| (lo.min(a.0), hi.max(a.0)));
        (lo + hi) * 0.5
    };
    let mut left: Vec<(f32, f32, &'static oculum_core::AnatomyStructure)> = Vec::new();
    let mut right: Vec<(f32, f32, &'static oculum_core::AnatomyStructure)> = Vec::new();
    for a in anchors {
        // Fundus: fovea and macula always label toward the temporal side (screen left for the
        // right eye), so their leaders never run across the optic disc.
        let temporal_first = fundus && matches!(a.2.id, "fovea" | "macula");
        let side = if temporal_first || a.0 < mid { &mut left } else { &mut right };
        if side.len() < per_side {
            side.push(a);
        }
    }
    let mut placed: Vec<(f32, f32, f32, f32, bool, &'static oculum_core::AnatomyStructure)> = Vec::new();
    for (is_right, list) in [(false, &mut left), (true, &mut right)] {
        list.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
        let n = list.len();
        if n == 0 {
            continue;
        }
        // Ideal y = anchor y; then resolve overlaps top-down and bottom-up (stable order).
        let last_y = y_max - 24.0;
        let mut ys: Vec<f32> = list.iter().map(|a| (a.1 - 12.0).clamp(y_min, last_y)).collect();
        for i in 1..n {
            ys[i] = ys[i].max(ys[i - 1] + row_h);
        }
        if let Some(last) = ys.last().copied() {
            if last > last_y {
                ys[n - 1] = last_y;
                for i in (0..n - 1).rev() {
                    ys[i] = ys[i].min(ys[i + 1] - row_h);
                }
            }
        }
        for (i, (ax, ay, st)) in list.iter().copied().enumerate() {
            let cw = chip_w(st);
            let cx = if is_right { x_max - cw } else { x_min };
            // Narrow displays use the corners rather than covering the globe.
            let cy = if !compact { ys[i] } else if i == 0 && (n == 2 || ay < h * 0.5) {
                y_min
            } else {
                last_y
            };
            placed.push((cx, cy, ax, ay, is_right, st));
        }
    }

    // Leader lines with a short horizontal elbow + anchor dots (one vector canvas under chips).
    let mut shape = Shape::new();
    for (cx, cy, ax, ay, is_right, st) in placed.iter().copied() {
        let selected = s.selected == Some(st.id);
        let hovered = s.hovered == Some(st.id);
        let col = if selected { ACCENT } else if hovered { GOLD } else { Color::srgb(0x141c26) };
        let cw = chip_w(st);
        let ey = cy + 12.0;
        let ex = if is_right { cx } else { cx + cw };
        let elbow = if is_right { ex - 12.0 } else { ex + 12.0 };
        let width = if selected || hovered { 1.7 } else { 1.1 };
        // White halo under a dark line: readable on the dark 3D stage and the light 2D paper alike.
        shape = shape
            .stroke(vec![[ex, ey], [elbow, ey], [ax, ay]], width + 2.4, Color::WHITE.alpha(0.92))
            .stroke(vec![[ex, ey], [elbow, ey], [ax, ay]], width, col)
            .rounded_rect([ax - 4.0, ay - 4.0, 8.0, 8.0], 4.0, Color::WHITE)
            .rounded_rect([ax - 2.4, ay - 2.4, 4.8, 4.8], 2.4, col);
    }
    layer = layer.child(canvas(shape).key("atlas-leaders").absolute(0.0, 0.0).size(w, h));

    for (cx, cy, _ax, _ay, _r, st) in placed {
        let selected = s.selected == Some(st.id);
        let hovered = s.hovered == Some(st.id);
        let sw = if section {
            section_color(st.id).map_or_else(|| hexc(st.color, MUTED), Color::srgb)
        } else {
            hexc(st.color, MUTED)
        };
        let label = chip_name(st);
        let name = if label.chars().count() > limit {
            format!("{}…", label.chars().take(limit - 1).collect::<String>())
        } else {
            label.to_string()
        };
        let chip = el()
            .key(format!("lbl-{}", st.id))
            .role("button")
            .label(st.name)
            .focusable(true)
            .absolute(cx, cy)
            .size(chip_w(st), 24.0)
            .px(5.0)
            .center_y()
            .gap(5.0)
            .radius(12.0)
            .fill(if selected {
                ACCENT_DIM
            } else if hovered {
                CARD_HI
            } else {
                glass()
            })
            .border(
                1.0,
                if selected {
                    ACCENT
                } else if hovered {
                    GOLD
                } else {
                    BORDER_HI
                },
            )
            .child(el().size(9.0, 9.0).radius(4.5).fill(sw).border(1.0, BORDER_HI))
            .child(txt(
                name,
                8.8,
                if selected { 650.0 } else { 550.0 },
                if selected { ACCENT_INK } else { TEXT },
            ).single_line().min_w(0.0))
            .on_press(move |s: &mut AppState| s.select_structure(Some(st.id)))
            .on_hover_change(move |s: &mut AppState, inside: bool, tx: &mut Tx| {
                if inside {
                    s.hovered = Some(st.id);
                } else if s.hovered == Some(st.id) {
                    s.hovered = None;
                }
                tx.instant();
            });
        layer = layer.child(chip);
    }
    layer
}

/// Shown only if the WebGPU eye pipeline fails; the boot shell is the single loading screen.
fn shader_failed_overlay(m: &Metrics) -> El {
    let card_w = (m.center_w.min(360.0).max(210.0) - 16.0).max(180.0);
    el()
        .key("atlas-shader-failed")
        .absolute(m.center_x, 8.0)
        .w(m.center_w)
        .h(m.panel_h())
        .fill(STAGE)
        .center()
        .child(
            col()
                .w(card_w)
                .padding(13.0)
                .gap(8.0)
                .radius(3.0)
                .fill(glass())
                .border(1.0, RED.alpha(0.6))
                .shadow(4.0, 18.0, Color::srgb(0x0b1119).alpha(0.35))
                .child(txt("3D shader unavailable", 11.6, 650.0, RED))
                .child(txt("WebGPU pipeline could not start in this browser", 8.8, 500.0, MUTED))
                .child(para(
                    "Try a current Chromium-based browser with WebGPU enabled, or reload the page. The rest of the app still works without the 3D shader.",
                    9.6,
                    PANEL_TEXT,
                )),
        )
}

#[cfg(not(target_arch="wasm32"))]
fn surface_for(s:&AppState,cx:&mut Cx<AppState>,w:f32,h:f32,aspect:f32)->(El,ShaderStatus){
    let spec = ShaderSpec::new(crate::eye::EYE_WGSL);
    let shader_state = cx.shader_status(&spec);
    // Adaptive quality: draft while the camera moves, refined full-quality frame once still.
    let mut draft_kind = s.draft_kind();
    // Any click / toggle that changes the image renders a lite frame immediately, then refines.
    if draft_kind == 0 && refine_pending(cx, scene_sig(s, aspect)) {
        draft_kind = 1;
    }
    let budget=if draft_kind>0 {480_000.}else{f32::INFINITY};
    let shader=eye_shader(s,aspect,draft_kind,false);
    (crate::eye::raster_layer(shader,w,h,budget),shader_state)
}

pub(super) fn geometry(s:&AppState,m:&Metrics,section:bool)->[f32;6]{
    let slicing = section || s.slicer_3d;
    let view_y = if section { 6.0 } else {
        6.0 + CAMERA_ROW * (CameraPreset::ALL.len() / camera_columns(m.center_w)) as f32
    };
    let top = view_y + 56.0;
    let bar_h = if slicing {
        112.0
    } else if s.show_adjust {
        18.0 + 43.0 * (6 / slider_columns(m.center_w)) as f32
    } else if s.scenario().time.play_speed > 0.0 {
        if m.center_w<480. {152.}else{136.}
    } else {
        if m.center_w<480. {108.}else{92.}
    };
    let bar_y = m.main_h - bar_h - 6.0;
    // Keep shader, gesture coordinates, ID buffer and leader lines in the exact
    // same local rectangle, including with just one desktop panel collapsed.
    let available_w = m.center_w - if slicing { 34.0 } else { 0.0 };
    let available_h = (bar_y - top - 4.0).max(1.0);
    let w = available_w.min(3.0 * available_h);
    let h = available_h.min(w / 0.35);
    let x = m.center_x + (available_w - w) * 0.5;
    let y = top + (available_h - h) * 0.5;
    [x,y,w,h,view_y,bar_y]
}

fn atlas_stage(s: &AppState, cx: &mut Cx<AppState>, m: &Metrics) -> El {
    let section = s.camera == CameraPreset::Section;
    let slicing = section || s.slicer_3d;
    let [x,y,w,h,view_y,bar_y]=geometry(s,m,section);
    let aspect = w / h;
    crate::eye::set_section_fit(aspect, 0.5, 1.0);
    #[cfg(target_arch="wasm32")]
    let (surface,shader_state)={
        let [_,_,ow,oh,_,_]=geometry(s,m,!section);
        crate::eye::tiles::surface(s,cx,w,h,aspect,[ow,oh])
    };
    #[cfg(not(target_arch="wasm32"))]
    let (surface,shader_state)=surface_for(s,cx,w,h,aspect);
    crate::publish_shader_state(shader_state == ShaderStatus::Ready, shader_state == ShaderStatus::Failed);
    let viewport = el()
        .absolute(x, y)
        .size(w, h)
        .on_wheel(move |s: &mut AppState, ev: WheelEvent, tx: &mut Tx| {
            if ev.touch {
                // Two fingers moving together pan; their spread arrives as magnify.
                if s.camera == CameraPreset::Fundus {
                    return false;
                }
                if s.camera == CameraPreset::Section {
                    let k = 2.0 / h.max(1.0);
                    s.pan = [s.pan[0] + ev.dx * k, s.pan[1] - ev.dy * k];
                } else {
                    let k = crate::eye::mm_per_px(&crate::eye::camera_cfg_for(s), h);
                    s.pan = [s.pan[0] - ev.dx * k, s.pan[1] + ev.dy * k];
                }
                s.mark_interaction();
                tx.instant();
                tx.wake_after(REFINE_DELAY);
                return true;
            }
            // Rune reports positive dy/ticks as "wheel up" (content moved down), which is
            // the natural zoom-in direction. Pixel-precise trackpad deltas scale smoothly;
            // notched wheels step about 15% per line.
            let raw = if ev.dy.abs() > 0.01 { ev.dy } else { ev.dx };
            if raw.abs() < 0.001 && ev.ticks.is_none() {
                return false;
            }
            let amount = if let Some(t) = ev.ticks {
                if t.abs() > 1e-4 { t * 0.16 } else if ev.precise { raw * 0.0012 } else { raw.signum() * 0.16 }
            } else if ev.precise {
                raw * 0.0012
            } else {
                raw.signum() * 0.16
            };
            if amount.abs() < 1e-5 {
                return false;
            }
            s.zoom_by(amount.exp());
            s.mark_interaction();
            tx.instant();
            tx.wake_after(REFINE_DELAY);
            true
        })
        .on_magnify(|s: &mut AppState, ev: MagnifyEvent, tx: &mut Tx| {
            // Accept the zero-delta Began: declining it gives the whole pinch away.
            if ev.delta.abs() < 1e-5 {
                return true;
            }
            s.zoom_by((1.0_f32 + ev.delta).clamp(0.6_f32, 1.4_f32));
            s.mark_interaction();
            tx.instant();
            tx.wake_after(REFINE_DELAY);
            true
        })
        .child(
            el()
                .key("atlas-view")
                .w_full()
                .h_full()
                .child(surface)
                .on_pointer_move_local(|s: &mut AppState, p, tx| {
                    if !p.pressing && !s.pointer_drag {
                        crate::picking::request(s, tx, p.w, p.h, p.x, p.y, false);
                    }
                })
                .on_hover_change(|s: &mut AppState, inside, _| {
                    if !inside { crate::picking::leave(s); }
                })
                .on_drag(move |s: &mut AppState, d: &mut Drag, tx: &mut Tx| match d.phase {
                    Phase::Down => {
                        crate::picking::leave(s);
                        s.drag_yaw = s.orbit_yaw;
                        s.drag_pitch = if s.camera == CameraPreset::Section { s.slice_offset } else { s.orbit_pitch };
                        s.drag_pan = s.pan;
                        s.pointer_drag = true;
                        let mods = d.press_mods();
                        let pan = s.camera != CameraPreset::Fundus && (s.pan_mode || mods.shift || mods.ctrl || mods.alt);
                        d.data = if pan { 1.0 } else { 0.0 };
                    }
                    Phase::Move if d.data > 0.5 => {
                        // Pan: the image follows the pointer.
                        if s.camera == CameraPreset::Section {
                            let k = 2.0 / d.h.max(1.0);
                            s.pan = [s.drag_pan[0] + d.dx * k, s.drag_pan[1] - d.dy * k];
                        } else if s.camera != CameraPreset::Fundus {
                            let cfg = crate::eye::camera_cfg_for(s);
                            let k = crate::eye::mm_per_px(&cfg, d.h);
                            s.pan = [s.drag_pan[0] - d.dx * k, s.drag_pan[1] + d.dy * k];
                        }
                        tx.instant();
                    }
                    Phase::Move if s.camera == CameraPreset::Section => {
                        // MRI-style: drag up / down scrolls through slices (~0.06 mm per pixel).
                        let v = s.drag_pitch - d.dy * 0.06 / s.zoom.max(0.3);
                        s.set_slice_offset(v);
                        tx.instant();
                    }
                    Phase::Move => {
                        let fundus = s.camera == CameraPreset::Fundus;
                        let sens = if fundus { 0.004 } else { 0.008 };
                        let turn = if crate::eye::fundus_mirrored(s) { -d.dx } else { d.dx };
                        s.orbit_yaw = s.drag_yaw - turn * sens;
                        s.orbit_pitch = s.drag_pitch + d.dy * 0.006;
                        if fundus {
                            s.orbit_yaw = s.orbit_yaw.clamp(-0.75, 0.75);
                            s.orbit_pitch = s.orbit_pitch.clamp(-0.55, 0.55);
                        } else {
                            s.orbit_pitch = s.orbit_pitch.clamp(-1.2, 1.2);
                        }
                        tx.instant();
                    }
                    Phase::Up => {
                        s.pointer_drag = false;
                        if !d.cancelled() && d.dx.abs() + d.dy.abs() < 5.0 && d.data < 0.5 {
                            crate::picking::request(s, tx, d.w, d.h, d.x, d.y, true);
                        } else {
                            s.mark_interaction();
                        }
                        tx.instant();
                        tx.wake_after(REFINE_DELAY);
                    }
                })
        )
        .child(if shader_state==ShaderStatus::Ready {labels_overlay(s, w, h, aspect)}else{el()});
    let mut host = el()
        .key("atlas-host")
        .w_full()
        .h_full()
        .fill(STAGE)
        .child(viewport);
    let status = if shader_state == ShaderStatus::Pending {
        "Preparing the eye model…".to_string()
    } else if s.quiz_answer.is_some() && m.w < 860.0 {
        "Open Systems to review your answer".to_string()
    } else if s.quiz.is_some() {
        "Identify the structure".to_string()
    } else if s.dissect {
        format!("Dissect · select to remove · {} hidden", s.hidden.len())
    } else if s.pan_mode && s.camera != CameraPreset::Fundus {
        "Drag to pan · Fit resets the view".to_string()
    } else if let Some(st) = s.hovered.or(s.selected).and_then(structure) {
        st.name.to_string()
    } else if section {
        "Drag up or down to change slice".to_string()
    } else if s.camera == CameraPreset::Pathway {
        "Amber · right field     Blue · left field".to_string()
    } else if m.w < 860.0 {
        "Drag to look around · Tap to inspect".to_string()
    } else {
        "Drag to look around · Scroll to zoom · Click to inspect".to_string()
    };
    #[cfg(target_arch="wasm32")]
    let status=if let Some(message)=crate::eye::tiles::loading().filter(|_|!s.pointer_drag){
        let dots=["·  ","·· ","···"," ··","  ·"][(cx.unix_ms()/155) as usize%5];
        format!("{message}  {dots}")
    }else{status};
    let instruments = col()
        .key("eye-instruments")
        .absolute(m.center_x, bar_y)
        .w(m.center_w)
        .child(if slicing {
            section_bar(s, m.center_w)
        } else if s.show_adjust {
            sliders_bar(s, m.center_w)
        } else {
            eye_progression_bar(s, m.center_w)
        });
    // `atlas-host` fills the main stack (below the top bar); all overlay coordinates are local to
    // it, so they share the same origin as the side panels and the stage shader.
    if !section {
        host = host.child(row().absolute(m.center_x, 4.0).w(m.center_w).justify_center()
            .child(camera_bar(s, m.center_w)));
    }
    host = host.child(row().absolute(m.center_x, view_y + 3.0).w(m.center_w).justify_center()
            .child(view_bar(s, m.center_w)))
        .child(txt(status, 9.8, 600.0, if s.hovered.is_some() { GOLD } else { PANEL_TEXT })
            .key("eye-status").absolute(m.center_x, view_y + 41.0).w(m.center_w).single_line().align(rune::Align::Center))
        .child(instruments);
    if slicing && h >= 60.0 {
        host = host.child(slice_scrollbar(s, m.center_x + m.center_w - 30.0, y, h));
    }
    // Keep controls usable while the first frame is prepared. This is GPU
    // setup, not a byte counter: the shaders are already in the wasm module.
    if shader_state==ShaderStatus::Pending && h>72. {
        let tick=(cx.unix_ms()/80) as usize;
        let mut ring=Shape::new();
        for i in 0..12 {
            let a=(i as f32)*std::f32::consts::TAU/12.;
            let fade=((i+12-tick%12)%12) as f32/12.;
            ring=ring.rounded_rect([14.+12.*a.cos(),14.+12.*a.sin(),4.,4.],2.,GOLD.alpha(1.-0.85*fade));
        }
        host=host.child(col().absolute(x,y+(h-62.)*0.5).w(w).gap(8.).center()
            .child(canvas(ring).size(32.,32.))
            .child(txt(if section{"Loading 2D section"}else{"Loading 3D eye"},12.,600.,PANEL_TEXT)));
        cx.wake_at_unix(cx.unix_ms()+80);
    }
    if shader_state == ShaderStatus::Failed {
        host = host.child(shader_failed_overlay(m));
    }
    host
}

pub fn panels(s: &AppState, cx: &mut Cx<AppState>, m: &Metrics) -> (El, El, El) {
    if let Some(study)=&s.mri {return crate::eye::mri::panels(s,study,m);}
    if s.micro {
        return crate::cells::view::panels(s, cx, m);
    }
    (atlas_left(s, m), atlas_stage(s, cx, m), atlas_right(s, m))
}

thread_local! {
    /// (last scene signature, unix ms when it last changed)
    static SCENE_SIG: std::cell::Cell<(u64, i64)> = const { std::cell::Cell::new((0, 0)) };
}

/// Signature of everything that changes the 3D image except time (clicks, toggles, presets).
/// Hover is excluded (a hover highlight should not drop the frame to the lite draft), and values
/// are hashed directly (no per-frame string formatting).
pub(crate) fn scene_sig(s: &AppState, aspect: f32) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for v in [
        aspect, s.orbit_yaw, s.orbit_pitch, s.zoom, s.cutaway, s.explode, s.light, s.accommodation, s.flow,
        s.slice_offset, s.cell_sev, s.pan[0], s.pan[1], s.style.code(),
    ] {
        v.to_bits().hash(&mut h);
    }
    (s.camera as u8, s.slice_plane as u8, s.quality as u8, s.scenario_id as u8).hash(&mut h);
    (s.ray_tracing, s.slicer_3d, s.slicer_flip, s.micro, s.cell_o2, s.cell_histo, s.cell_2d, s.labels, s.isolate).hash(&mut h);
    (s.cell_stress, s.cell_selected, s.selected, s.scenario_eye as u8).hash(&mut h);
    s.system_visible.hash(&mut h);
    s.hidden.hash(&mut h);
    h.finish()
}

/// True while a recent change is waiting for its full-quality refine (~170 ms after the last
/// change); schedules the view rebuild that performs the refine.
pub(crate) fn refine_pending(cx: &mut Cx<AppState>, sig: u64) -> bool {
    let now = cx.unix_ms();
    let (last, at) = SCENE_SIG.with(|c| c.get());
    if last == 0 {
        SCENE_SIG.with(|c| c.set((sig, now - 1000)));
        return false;
    }
    if sig != last {
        SCENE_SIG.with(|c| c.set((sig, now)));
        cx.wake_at_unix(now + 170);
        return true;
    }
    if now - at < 160 {
        cx.wake_at_unix(at + 170);
        return true;
    }
    false
}

#[cfg(test)]
#[test]
fn rune_eye_stage_layout() {
    fn check<const W: u32, const H: u32>(left: bool, right: bool) {
        let mut s = AppState::new();
        s.left_open = left;
        s.right_open = right;
        s.selected = Some("iris");
        let m = Metrics::atlas(W as f32, H as f32, left, right);
        let mut rt = rune::Runtime::new(
            s,
            |s, cx| atlas_stage(s, cx, &Metrics::atlas(W as f32, H as f32, s.left_open, s.right_open)),
            (m.w, m.main_h),
            rune::Env::new(true, 2.0),
        );
        for (section, adjust, slicer) in [
            (false, false, false),
            (false, true, false),
            (false, false, true),
            (true, false, false),
            (false, false, false),
        ] {
            let mut expected = [0.0; 6];
            rt.update(|s, tx| {
                if s.camera == CameraPreset::Section {
                    // Return to 3D with the episode timeline visible.
                    s.scenario_id = oculum_vision::ScenarioId::Vasospasm;
                }
                s.set_dimension_2d(section);
                s.set_slicer_3d(slicer);
                s.show_adjust = adjust;
                expected = geometry(s, &m, section);
                tx.instant();
            });
            rt.frame(1.0 / 60.0);
            let rows = rt.elements();
            for e in rows.iter().filter(|e| e.text.is_some() || e.label.is_some()) {
                let [x, _, w, _] = e.rect;
                assert!(!e.text_cut && x >= m.center_x - 0.5 && x + w <= m.center_x + m.center_w + 0.5,
                    "{W}×{H}: clipped {:?} {:?} at {:?}", e.label, e.text, e.rect);
            }
            let rect = |key: &str| {
                let r = rows.iter().find(|e| e.key.as_deref() == Some(key)).unwrap().rect;
                let [x, y, w, h] = r;
                assert!(x >= m.center_x - 0.5 && x + w <= m.center_x + m.center_w + 0.5
                    && y >= 0.0 && y + h <= m.main_h + 0.5 && w > 0.0 && h > 0.0,
                    "{key} {r:?} outside {m:?}");
                r
            };
            let viewport = rect("atlas-view");
            for (actual, planned) in viewport.into_iter().zip(expected) {
                assert!((actual - planned).abs() <= 0.5, "{viewport:?} vs {expected:?}");
            }
            let mut bottom = 0.0;
            for key in ["eye-cameras", "eye-tools", "eye-status", "atlas-view", "eye-instruments"] {
                if section && key == "eye-cameras" { continue; }
                let [_, y, _, h] = rect(key);
                assert!(y >= bottom - 0.5, "{W}×{H}: {key} at {y} overlaps {bottom}");
                bottom = y + h;
            }
            if section || slicer {
                assert!(rect("slice-scrollbar")[0] >= viewport[0] + viewport[2]);
                rect("sl-slice");
            } else if adjust {
                for key in ["sl-cut", "sl-exp", "sl-light", "sl-acc", "sl-flow"] {
                    rect(key);
                }
            }
        }
    }
    check::<320, 568>(false, false);
    check::<375, 667>(false, false);
    check::<860, 640>(true, true);
    check::<1440, 900>(true, true);
    check::<1440, 900>(false, true);
}
