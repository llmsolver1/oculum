//! Optics Lab: exact meridional Snell ray trace, reduced-eye readouts and blur preview, laid out
//! as a flat technical workspace with floating controls and readouts.

use oculum_optics::{EMMETROPE, evaluate_reduced_eye};
use rune::{Color, Cx, El, ScrollSpec, col, el, row};

use crate::state::{AppState, Mode, MAX_ACCOMMODATION_D};
use crate::theme::*;

fn fmt_signed(v: f64, digits: usize) -> String {
    format!("{}{:.*}", if v >= 0.0 { "+" } else { "" }, digits, v)
}

fn preset_btn(label: &'static str, active: bool, preset: &'static str) -> El {
    el()
        .role("button")
        .focusable(true)
        .grow(1.0)
        .min_w(0.0)
        .min_h(36.0)
        .px(3.0)
        .center()
        .radius(2.0)
        .fill(if active { ACCENT } else { CARD })
        .border(1.0, if active { ACCENT } else { BORDER })
        .hover_fill(if active { ACCENT } else { CARD_HI })
        .child(txt(
            label,
            10.5,
            600.0,
            if active { BG } else { PANEL_TEXT },
        ).shrink().wrap())
        .on_press(move |s: &mut AppState| s.apply_optics_preset(preset))
}

fn focus_controls(s: &AppState, sw: f32) -> El {
    let preset_active = |p: &str| match p {
        "emmetrope" => (s.axial_length_mm - 24.0).abs() < 0.3,
        "myope" => s.axial_length_mm > 24.6,
        _ => s.axial_length_mm < 23.4,
    };
    let axial = slider("opt-axial", "Axial length", s.axial_length_mm as f32, 21.0, 27.0, format!("{:.2} mm", s.axial_length_mm), sw, |s| s.axial_length_mm as f32, |s, v| s.set_axial_length(f64::from(v)));
    let acc = slider("opt-acc", "Accommodation", s.accommodation, 0.0, 1.0, format!("{:.2} · {:.1} D", s.accommodation, f64::from(s.accommodation) * MAX_ACCOMMODATION_D), sw, |s| s.accommodation, |s, v| s.set_accommodation(v));
    let light = slider("opt-light", "Pupil light", s.light, 0.0, 1.0, format!("{:.0}%", s.light * 100.0), sw, |s| s.light, |s, v| s.set_light(v));
    col()
        .w_full()
        .gap(9.0)
        .child(
            col()
                .w_full()
                .gap(4.0)
                .child(block_title("PRESETS"))
                .child(
                    row()
                        .w_full()
                        .gap(4.0)
                        .child(preset_btn("Emmetrope", preset_active("emmetrope"), "emmetrope"))
                        .child(preset_btn("Myope", preset_active("myope"), "myope"))
                        .child(preset_btn("Hyperope", preset_active("hyperope"), "hyperope")),
                ),
        )
        .child(col().w_full().gap(7.0).child(axial).child(acc).child(light))
}

fn optics_left(s: &AppState, m: &Metrics) -> El {
    if !m.left_open {
        return panel_rail(m.left_rail_x(), 8.0, "Open optics controls", true);
    }
    let body = col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec { stick_bottom: false })
        .padding(8.0)
        .gap(9.0)
        .child(panel_head("OPTICS LAB", "Focus the eye"))
        .child(focus_controls(s, m.left_w - 22.0))
        .child(rule_line())
        .child(
            col()
                .w_full()
                .gap(5.0)
                .child(block_title("HOW IT WORKS"))
                .child(para("Exact tracer: parallel rays refract by vector Snell's law at the anterior and posterior cornea and lens surfaces, then meet the retina plane. The readout also shows a clinical reduced-eye estimate.", 10.1, PANEL_TEXT))
                .child(para("Axial length 1 mm ≈ 2.5–3 D. A longer eye focuses in front of the retina (myopia); a shorter eye behind it (hyperopia). Accommodation steepens the lens and shifts focus forward; the reduced-eye estimate maps the slider to 9.5 D at age 30.", 10.1, MUTED))
                .child(note("Teaching model — not a prescription and not a clinical refraction.", GOLD)),
        );
    flat_panel(
        m.left_x(),
        8.0,
        m.left_w,
        m.panel_h(),
        "OPTICS CONTROLS",
        Some(badge("Snell · 4 surfaces", ACCENT)),
        Some(true),
        body,
    )
}

fn optics_stage(s: &AppState, m: &Metrics) -> El {
    let trace = s.optics_trace();
    let ev = s.optics_eval();
    let relaxed = evaluate_reduced_eye(&oculum_optics::ReducedEyeInput {
        axial_length_mm: s.axial_length_mm,
        accommodation_d: 0.0,
        ..EMMETROPE
    });
    let cls = relaxed.classification.label();
    let cls_color = match cls {
        "emmetropic" => ACCENT_INK,
        "myopic" => GOLD,
        _ => PURPLE,
    };
    let trace_caption = format!(
        "Exact fan through four spherical surfaces: paraxial focus {:.2} mm from the corneal apex, retina at {:.1} mm. Retinal RMS spot {:.0} µm, max retinal spot {:.2} mm.",
        trace.paraxial_focus_z,
        trace.retina_z,
        trace.retinal_rms_spot_mm * 1000.0,
        trace.max_retinal_spot_mm
    );
    let blur_caption = format!(
        "Distance target through the current focus: {} (logMAR {:.2}), blur circle {:.0} µm ({:.1}′) for a {:.1} mm pupil. Relaxed refraction {} D.",
        ev.acuity.snellen,
        ev.acuity.log_mar,
        ev.acuity.blur_circle_mm * 1000.0,
        ev.blur_arcmin,
        pupil_diameter(s),
        fmt_signed(relaxed.refraction_d, 2)
    );
    let cw = m.center_w;
    let inner_w = cw - 20.0;
    // Exact aspect ratios (no stretching): clamp height, derive width, centre.
    let diag_aspect = crate::raster::DIAG_W as f32 / crate::raster::DIAG_H as f32;
    let blur_aspect = crate::raster::BLUR_W as f32 / crate::raster::BLUR_H as f32;
    let diag_h = (inner_w / diag_aspect).clamp(140.0, 290.0);
    let diag_w = (diag_h * diag_aspect).min(inner_w);
    let diag_h = diag_w / diag_aspect;
    let blur_h = (inner_w / blur_aspect).clamp(170.0, 340.0);
    let blur_w = (blur_h * blur_aspect).min(inner_w);
    let blur_h = blur_w / blur_aspect;
    let mut trace_body = col()
            .w_full()
            .gap(7.0)
            .child(txt("How the eye focuses light", 16.0, 650.0, TEXT).w_full().wrap())
            .child(
                row().w_full().justify_center().child(
                    el()
                        .key("optics-diagram")
                        .w(diag_w)
                        .h(diag_h)
                        .radius(2.0)
                        .clip_rounded(2.0)
                        .fill(STAGE)
                        .border(1.0, BORDER)
                        .pixels(&s.caches.optics_diagram),
                ),
            );
    // On a phone the controls sheet covers the ray trace during adjustment.
    if m.w < 860.0 {
        trace_body = trace_body.child(focus_controls(s, inner_w - 4.0).key("inline-focus"));
    }
    let card1 = section_card(
        if cw < 400.0 { "EXACT 2D RAY TRACE" } else { "EXACT 2D MERIDIONAL RAY TRACE" },
        Some(badge(cls, cls_color)),
        trace_body.child(para(trace_caption, 11.5, PANEL_TEXT)),
    );
    let card2 = section_card(
        if cw < 440.0 { "RETINAL BLUR ESTIMATE" } else { "RETINAL BLUR ESTIMATE · SIMULATED ACUITY" },
        Some(badge(format!("pupil {:.1} mm", pupil_diameter(s)), MUTED)),
        col()
            .w_full()
            .gap(7.0)
            .child(
                row().w_full().justify_center().child(
                    el()
                        .key("optics-blur")
                        .w(blur_w)
                        .h(blur_h)
                        .radius(2.0)
                        .clip_rounded(2.0)
                        .fill(STAGE)
                        .border(1.0, BORDER)
                        .pixels(&s.caches.optics_blur),
                ),
            )
            .child(para(blur_caption, 11.5, PANEL_TEXT)),
    );
    let content = col()
        .w_full()
        .gap(8.0)
        .child(card1)
        .child(card2)
        .child(note(
            "Schematic teaching visualization. Focus on the retina = emmetropic; in front = myopic; behind = hyperopic. Real eyes have aspheric surfaces, higher-order aberrations and a gradient-index lens.",
            MUTED,
        ).padding(2.0));
    let workspace = col()
        .key("optics-scroll")
        .absolute(m.center_x, 8.0)
        .w(cw)
        .h(m.panel_h())
        .scroll(ScrollSpec { stick_bottom: false })
        .child(content);
    el()
        .key("optics-workspace")
        .w_full()
        .h_full()
        .fill(BG)
        .child(workspace)
}

fn pupil_diameter(s: &AppState) -> f64 {
    2.0 * f64::from(crate::state::pupil_radius_for_light(s.light).clamp(1.25, 4.2))
}

fn optics_right(s: &AppState, m: &Metrics) -> El {
    if !m.right_open {
        return panel_rail(m.right_rail_x(), 8.0, "Open readouts", false);
    }
    let trace = s.optics_trace();
    let ev = s.optics_eval();
    let relaxed = evaluate_reduced_eye(&oculum_optics::ReducedEyeInput {
        axial_length_mm: s.axial_length_mm,
        accommodation_d: 0.0,
        ..EMMETROPE
    });
    let cls = relaxed.classification.label();
    let cls_color = match cls {
        "emmetropic" => ACCENT_INK,
        "myopic" => GOLD,
        _ => PURPLE,
    };
    let focus_verdict = if trace.defocus_mm > 0.45 {
        "(in front of retina)"
    } else if trace.defocus_mm < -0.45 {
        "(behind retina)"
    } else {
        "(on retina)"
    };
    let content = col()
        .w_full()
        .gap(7.0)
        .child(panel_head("OPTICS LAB", "Readouts"))
        .child(
            col()
                .w_full()
                .gap(0.0)
                .child(metric_row("Classification (relaxed)", cls.to_string(), cls_color))
                .child(metric_row("Relaxed refraction (corneal plane)", format!("{} D", fmt_signed(relaxed.refraction_d, 2)), TEXT))
                .child(metric_row("Spectacle refraction", format!("{} D", fmt_signed(relaxed.spectacle_refraction_d, 2)), TEXT))
                .child(metric_row("Axial length", format!("{:.2} mm", s.axial_length_mm), TEXT))
                .child(metric_row("Paraxial focus", format!("{:.2} mm", trace.paraxial_focus_z), ACCENT_INK))
                .child(metric_row("Focus vs retina", format!("{} mm {}", fmt_signed(trace.defocus_mm, 2), focus_verdict), if trace.defocus_mm.abs() < 0.45 { ACCENT_INK } else { GOLD }))
                .child(metric_row("Retinal blur circle (current focus)", format!("{:.1} µm · {:.1}′", ev.blur_circle_mm * 1000.0, ev.blur_arcmin), TEXT))
                .child(metric_row("Distance acuity (current focus)", format!("{} · logMAR {:.2}", ev.acuity.snellen, ev.acuity.log_mar), TEXT))
                .child(metric_row("Accommodation applied", format!("{:.1} D of ~{:.1} D mean", f64::from(s.accommodation) * MAX_ACCOMMODATION_D, ev.amplitude.mean), TEXT))
                .child(metric_row("Pupil diameter", format!("{:.1} mm", pupil_diameter(s)), TEXT)),
        )
        .child(rule_line())
        .child(
            col()
                .w_full()
                .gap(4.0)
                .child(block_title("MODEL NOTES"))
                .child(bullet("Exact 2D meridional fan, vector Snell refraction at 4 spherical surfaces (cornea anterior/posterior, lens anterior/posterior).", ACCENT))
                .child(bullet("Default lens radii 10 mm / −6 mm; refractive indices 1.376 cornea, 1.336 aqueous/vitreous, 1.42 lens.", ACCENT))
                .child(bullet("Reduced-eye refraction/acuity is an empirical clinical approximation for teaching, not a prescription.", ACCENT))
                .child(bullet("Accommodation slider maps to 9.5 D (mean amplitude at age 30) in the reduced-eye readout.", ACCENT)),
        )
        .child(button("Compare with Vision Lab →", false, |s: &mut AppState| s.set_mode(Mode::Vision)));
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
        "READOUTS",
        Some(badge("live · 1 mm = 2.5–3 D", MUTED)),
        Some(false),
        body,
    )
}

pub fn panels(s: &AppState, _cx: &mut Cx<AppState>, m: &Metrics) -> (El, El, El) {
    (optics_left(s, m), optics_stage(s, m), optics_right(s, m))
}
