//! Vision Lab: first-person scene compositor, perimetry-style maps, deterministic field metrics
//! and responsive pathophysiology controls.

use oculum_vision::{
    AuraMode, Eye, FieldMetrics, MonocularEye, ScenarioId, Side, scenario_by_id,
};
use rune::{Color, Cx, El, ElementShader, ScrollSpec, ShaderUniforms, Tx, col, el, row};

use crate::eye::view::scenario_list;
use crate::raster::{PERIM_H, PERIM_W, SCENE_H, SCENE_W};
use crate::state::{AppState, Mode, VisionScene, evidence_color};
use crate::theme::*;

const VISION_WGSL: &str = include_str!("vision.wgsl");

mod engine;
pub(crate) use engine::Lab;
use engine::visible;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) use engine::refresh_native;

pub(crate) fn poll(s: &mut AppState, t: f64, tx: &mut Tx) -> bool {
    #[cfg(target_arch = "wasm32")]
    { engine::poll(s, t, tx) }
    #[cfg(not(target_arch = "wasm32"))]
    {
        if s.mode != Mode::Vision || !s.vision_dirty {
            return false;
        }
        if s.scenario_playing && t - s.last_vision_refresh < 0.25 {
            tx.wake_after(std::time::Duration::from_millis(32));
            return false;
        }
        refresh_native(s);
        s.last_vision_refresh = t;
        true
    }
}

fn pending(s: &AppState, surface: El, w: f32) -> El {
    let surface = surface.center();
    if s.vision.failed {
        return surface.child(button("Retry field model", false, |s| s.vision.failed = false));
    }
    let width = (w * 0.62).min(180.);
    let x = width * 0.72 * (s.clock as f32 * 1.6 % 2. - 1.).abs();
    surface.child(col().gap(9.).center()
        .child(txt("Computing field model…", 11., 600., Color::WHITE))
        .child(el().size(width, 4.).fill(MUTED.alpha(0.35))
            .child(el().absolute(x, 0.).size(width * 0.28, 4.).fill(ACCENT))))
}

fn seg_button(label: &'static str, active: bool, f: impl Fn(&mut AppState) + 'static) -> El {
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
        .press_fill(INSET)
        .child(txt(
            label,
            10.5,
            600.0,
            if active { BG } else { PANEL_TEXT },
        ).shrink().wrap())
        .on_press(move |s: &mut AppState, tx: &mut Tx| {
            f(s);
            tx.instant();
        })
}

/* -------------------------------------------------------------------------- */
/* Left field guide                                                           */
/* -------------------------------------------------------------------------- */

fn guide_item(swatch_hex: &str, title: &'static str, body: &'static str) -> El {
    row()
        .w_full()
        .gap(7.0)
        .items_start()
        .child(
            el()
                .size(13.0, 13.0)
                .mt(1.0)
                .radius(1.0)
                .fill(hexc(swatch_hex, MUTED))
                .border(1.0, BORDER),
        )
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(1.0)
                .child(txt(title, 9.8, 650.0, TEXT))
                .child(para(body, 11.0, MUTED)),
        )
}

fn vision_left(s: &AppState, m: &Metrics) -> El {
    if !m.left_open {
        return panel_rail(m.left_rail_x(), 8.0, "Open field guide", true);
    }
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
                .child(eyebrow("FIELD ENGINE"))
                .child(section_title("Reading the maps")),
        )
        .child(
            col()
                .w_full()
                .gap(7.0)
                .child(guide_item(
                    "#ecdfc4",
                    "Seen",
                    "Warm parchment; brightness drops with partial transmission and peripheral vignette.",
                ))
                .child(guide_item(
                    "#06090f",
                    "Not seen",
                    "Deep ink scotoma (\"dead pixel\") or the physiological blind spot ~15° temporal.",
                ))
                .child(guide_item(
                    "#ffc36b",
                    "Positive phenomenon",
                    "Shimmer, camera-flash, scintillating aura border — warm gold light.",
                ))
                .child(guide_item(
                    "#1b3a4a",
                    "Homonymous",
                    "Same side in both eyes, respecting the vertical meridian (chiasm or cortex).",
                )),
        )
        .child(rule_line())
        .child(
            col()
                .w_full()
                .gap(2.0)
                .child(block_title("QUICK PATHOPHYSIOLOGY"))
                .child(scenario_list(s, false)),
        )
        .child(note(
            "Every map is illustrative output of the same deterministic Rust field engine as the first-person scene — not clinical perimetry and not a diagnosis.",
            MUTED,
        ));
    let right = badge(format!("{}", 9), ACCENT);
    flat_panel(
        m.left_x(),
        8.0,
        m.left_w,
        m.panel_h(),
        "FIELD GUIDE",
        Some(right),
        Some(true),
        body,
    )
}

/* -------------------------------------------------------------------------- */
/* Centre workspace cards                                                     */
/* -------------------------------------------------------------------------- */

fn scene_card(s: &AppState, cx: &Cx<AppState>, w: f32, phone: bool) -> El {
    let idx = s.vision_scene.idx();
    let surface = el().key("scene-canvas").w(w).h(w * SCENE_H as f32 / SCENE_W as f32)
        .radius(2.0).clip_rounded(2.0).fill(Color::BLACK).border(1.0, BORDER);
    let base = &s.caches.scene_base[idx];
    let scene = match visible(s) {
        Some(frame) if base.size().0 > 1 && crate::soft::on() => {
            let (fov, scene) = (s.scene_fov as f32, s.vision_scene);
            surface.child(crate::soft::layer(
                cx,
                crate::soft::Slot::Vision,
                (base.signature(), frame.field.signature(), fov.to_bits(), idx),
                [w, w * SCENE_H as f32 / SCENE_W as f32],
                400_000.,
                || {
                    let [picture, field] = [base, &frame.field].map(crate::soft::Texture::new);
                    crate::soft::vision(picture, field, fov, scene.half_width_deg(), scene.surround())
                },
            ))
        }
        Some(frame) if base.size().0 > 1 =>
            surface.shader(
                ElementShader::new(VISION_WGSL).texture(base).texture(&frame.field).uniforms(
                    [s.scene_fov as f32, s.vision_scene.half_width_deg()]
                        .into_iter()
                        .chain(s.vision_scene.surround())
                        .fold(ShaderUniforms::new(), |u, v| u.f32(v)),
                ),
            ),
        _ => pending(s, surface, w),
    };
    let mut tabs1 = row().w_full().gap(4.0);
    let mut tabs2 = row().w_full().gap(4.0);
    for scene in VisionScene::ALL {
        let active = s.vision_scene == scene;
        let b = seg_button(scene.label(), active, move |s: &mut AppState| s.set_vision_scene(scene));
        if scene.idx() < 2 {
            tabs1 = tabs1.child(b);
        } else {
            tabs2 = tabs2.child(b);
        }
    }
    let mut eye_row = row().w_full().gap(4.0);
    for eye in Eye::ALL {
        let active = s.eye == eye;
        eye_row = eye_row.child(seg_button(
            match eye {
                Eye::OD => "OD · right",
                Eye::OS => "OS · left",
                Eye::OU => "OU · both",
            },
            active,
            move |s: &mut AppState| s.set_eye(eye),
        ));
    }
    let mut fov_row = row().w_full().gap(4.0);
    for fov in [15i32, 30, 60, 90] {
        let active = s.scene_fov == fov;
        fov_row = fov_row.child(seg_button(
            match fov { 15 => "±15°", 30 => "±30°", 60 => "±60°", _ => "±90°" },
            active,
            move |s: &mut AppState| s.set_scene_fov(fov),
        ));
    }
    let caption = match s.eye {
        Eye::OU => "Binocular fusion: each point is seen if either eye sees it; defects in the monocular crescent of the only eye that sees a point are preserved.",
        Eye::OD => "Right eye · physiological blind spot at right ~15° temporal.",
        Eye::OS => "Left eye · physiological blind spot at left ~15° temporal.",
    };
    let right = badge(match s.eye { Eye::OD => "OD", Eye::OS => "OS", Eye::OU => "OU" }, ACCENT);
    let mut body = col()
        .w_full()
        .gap(7.0)
        .child(
            row()
                .w_full()
                .justify_center()
                .child(scene),
        );
    if phone {
        let label = format!("Scenario: {} ▾", s.scenario().short_title);
        body = body.child(button(label, false, |s| s.phone_sheet = 1).min_h(36.0));
        if s.scenario().time.play_speed > 0.0 {
            let play = button(if s.scenario_playing { "Pause" } else { "Play" }, true, |s| s.toggle_play());
            let speed = button(format!("{}×", s.play_mult), false, |s| {
                s.play_mult = if s.play_mult >= 4.0 { 0.5 } else { s.play_mult * 2.0 };
            });
            body = body
                .child(row().w_full().gap(6.0).center_y()
                    .child(play.min_h(36.0).min_w(72.0))
                    .child(txt(s.time_label(), 11.0, 600.0, TEXT).grow(1.0).min_w(0.0).wrap())
                    .child(speed.min_h(36.0).min_w(56.0)))
                .child(crate::time_slider(s, w - 4.0));
        }
    }
    let body = body.child(
            col()
                .w_full()
                .gap(4.0)
                .child(block_title("SCENE"))
                .child(tabs1)
                .child(tabs2)
                .child(block_title("EYE"))
                .child(eye_row)
                .child(block_title("FIELD VIEW · HALF-FOV"))
                .child(fov_row)
                .child(para(caption, 11.0, MUTED))
                .child(para(s.vision_scene.size_note(), 11.0, MUTED)),
        );
    section_card("FIRST-PERSON SCENE", Some(right), body)
}

fn controls_card(s: &AppState) -> El {
    let sc = s.scenario();
    let colr = evidence_color(sc.tier);
    let mut extra = col().w_full().gap(7.0);
    if sc.supports_aura_toggle {
        extra = extra.child(
            col()
                .w_full()
                .gap(3.0)
                .child(block_title("FIELD MECHANISM"))
                .child(
                    row()
                        .w_full()
                        .gap(4.0)
                        .child(seg_button("Migraine aura · CSD", s.aura_mode == AuraMode::Aura, |s: &mut AppState| s.set_aura_mode(AuraMode::Aura)))
                        .child(seg_button("TIA / stroke", s.aura_mode == AuraMode::Tia, |s: &mut AppState| s.set_aura_mode(AuraMode::Tia))),
                ),
        );
        extra = extra.child(
            col()
                .w_full()
                .gap(3.0)
                .child(block_title("AFFECTED HEMIFIELD · HOMONYMOUS").w_full().wrap())
                .child(
                    row()
                        .w_full()
                        .gap(4.0)
                        .child(seg_button("Right field", s.aura_side == Side::Right, |s: &mut AppState| s.set_aura_side(Side::Right)))
                        .child(seg_button("Left field", s.aura_side == Side::Left, |s: &mut AppState| s.set_aura_side(Side::Left))),
                )
                .child(para(
                    match s.aura_side {
                        Side::Right => "Contralateral left occipital V1 is modulated in the 3D Pathway view.",
                        Side::Left => "Contralateral right occipital V1 is modulated in the 3D Pathway view.",
                    },
                    10.5,
                    MUTED,
                )),
        );
    }
    if s.scenario_id == ScenarioId::Vasospasm {
        extra = extra.child(
            col()
                .w_full()
                .gap(3.0)
                .child(block_title("AFFECTED EYE"))
                .child(
                    row()
                        .w_full()
                        .gap(4.0)
                        .child(seg_button("Right OD", s.scenario_eye == MonocularEye::OD, |s: &mut AppState| s.set_scenario_eye(MonocularEye::OD)))
                        .child(seg_button("Left OS", s.scenario_eye == MonocularEye::OS, |s: &mut AppState| s.set_scenario_eye(MonocularEye::OS))),
                ),
        );
    }
    if matches!(s.scenario_id, ScenarioId::Vasospasm | ScenarioId::MigraineAura | ScenarioId::Immune) {
        extra = extra.child(
            col()
                .w_full()
                .gap(3.0)
                .child(block_title("SHIMMER"))
                .child(
                    row()
                        .w_full()
                        .gap(4.0)
                        .child(seg_button("Moving", !s.shimmer_still(), |s: &mut AppState| s.set_shimmer_still(false)))
                        .child(seg_button("Still", s.shimmer_still(), |s: &mut AppState| s.set_shimmer_still(true))),
                )
                .child(para("Shown slower than patients describe it, to stay within the limit for flashing content.", 10.5, MUTED)),
        );
    }
    let mut legend = col().w_full().gap(2.0);
    for item in sc.legend {
        legend = legend.child(
            row()
                .gap(5.0)
                .center_y()
                .child(el().size(6.0, 6.0).radius(1.0).fill(hexc(item.color, MUTED)))
                .child(flex_para(item.label, 10.5, PANEL_TEXT)),
        );
    }
    let (frame_time, frame_caption) = visible(s)
        .map(|f| (f.maps.time.clone(), f.maps.caption.clone()))
        .unwrap_or_else(|| (s.time_label(), String::new()));
    let body = col()
        .w_full()
        .gap(7.0)
        .child(
            row()
                .w_full()
                .justify_between()
                .gap(6.0)
                .center_y()
                .child(txt(sc.short_title, 14.0, 650.0, TEXT).grow(1.0).min_w(0.0).wrap())
                .child(badge(sc.tier.label(), colr)),
        )
        .child(para(sc.summary, 10.2, PANEL_TEXT))
        .child(extra)
        .child(col().w_full().gap(3.0).child(block_title("MODEL LEGEND")).child(legend))
        .child(
            col()
                .w_full()
                .gap(3.0)
                .padding(7.0)
                .radius(2.0)
                .fill(GOLD_BG.alpha(0.65))
                .border(1.0, GOLD.alpha(0.22))
                .child(txt(format!("EPISODE CAPTION · {frame_time}"), 10.5, 700.0, GOLD).w_full().wrap())
                .child(para(frame_caption, 11.5, TEXT)),
        );
    section_card("ACTIVE PATHOPHYSIOLOGY", Some(badge("field engine", MUTED)), body)
}

fn metric_tile(label: &'static str, value: String, sub: &'static str, color: Color) -> El {
    col()
        .w_full()
        .min_w(0.0)
        .gap(1.0)
        .padding(7.0)
        .radius(2.0)
        .fill(INSET)
        .border(1.0, BORDER)
        .child(txt(label, 10.0, 600.0, MUTED).w_full().wrap())
        .child(txt(value, 13.0, 650.0, color).w_full().wrap())
        .child(txt(sub, 10.0, 500.0, DIM).w_full().wrap())
}

/// Compares the baseline model with the patient's own estimate, using the number on screen.
fn loss_note(s: &AppState, od: Option<FieldMetrics>) -> String {
    let source = "Output of the field engine, not clinical perimetry.";
    match od {
        Some(m) if s.scenario_id == ScenarioId::Baseline => format!(
            "{source} The model shows {:.1}% right-eye loss here; the patient estimates about 7% in 2026.",
            m.central30_loss_pct
        ),
        _ => source.to_string(),
    }
}

fn metrics_card(s: &AppState) -> El {
    let grid = el().w_full().min_w(0.0).auto_fit_columns(132.0).gap(6.0);
    let metrics = visible(s).map(|f| f.maps.metrics);
    let grid = if let Some((od, os, ou)) = metrics {
        grid.child(metric_tile("RIGHT EYE · OD", format!("{:.1}%", od.central30_loss_pct), "central 30° loss", GOLD))
            .child(metric_tile("LEFT EYE · OS", format!("{:.1}%", os.central30_loss_pct), "central 30° loss", BLUE))
            .child(metric_tile("BINOCULAR · OU", format!("{:.1}%", ou.central30_loss_pct), "central 30° loss", ACCENT_INK))
            .child(metric_tile("OU FULL FIELD", format!("{:.1}%", ou.full_field_loss_pct), "whole field, by solid angle", PANEL_TEXT))
            .child(metric_tile("POSITIVE GLOW", format!("{:.2} / {:.2}", ou.peak_glow, ou.mean_glow), "peak / mean", AMBER))
            .child(metric_tile("MODELLED LESIONS", format!("{} / {}", od.lesion_count, os.lesion_count), "OD / OS", PANEL_TEXT))
    } else {
        grid.child(txt(if s.vision.failed { "Field model unavailable" } else { "Computing field model…" }, 10.2, 500.0, MUTED))
    };
    let body = col()
        .w_full()
        .gap(6.0)
        .child(grid)
        .child(note(loss_note(s, metrics.map(|m| m.0)), MUTED));
    section_card("MODEL OUTPUT", Some(badge("deterministic", MUTED)), body)
}

fn perimetry_card(s: &AppState, eye: MonocularEye, model_metrics: Option<FieldMetrics>, width: f32) -> El {
    let img_w = (width - 18.0).min(PERIM_W as f32);
    let is_od = eye == MonocularEye::OD;
    let active = match s.eye {
        Eye::OU => true,
        Eye::OD => is_od,
        Eye::OS => !is_od,
    };
    let accent = if is_od { GOLD } else { BLUE };
    let metric = model_metrics
        .map(|m| format!("{:.1}% central 30°", m.central30_loss_pct))
        .unwrap_or_else(|| "—".to_string());
    let foot = model_metrics
        .map(|m| {
            format!(
                "{} modelled lesion{} · full field {:.1}%",
                m.lesion_count,
                if m.lesion_count == 1 { "" } else { "s" },
                m.full_field_loss_pct
            )
        })
        .unwrap_or_default();
    let surface = el().size(img_w, img_w * PERIM_H as f32 / PERIM_W as f32)
        .radius(2.0).clip_rounded(2.0).fill(STAGE).border(1.0, BORDER);
    let map = match visible(s) {
        Some(frame) => surface.pixels(if is_od { &frame.maps.od } else { &frame.maps.os }),
        None => pending(s, surface, img_w),
    };
    let right = txt(metric, 10.5, 650.0, accent);
    let body = col()
        .w_full()
        .gap(5.0)
        .child(
            row()
                .w_full()
                .justify_center()
                .child(map),
        )
        .child(para(foot, 11.0, MUTED));
    col()
        .key(if is_od { "perim-card-od" } else { "perim-card-os" })
        .w(width)
        .min_w(0.0)
        .radius(3.0)
        .fill(CARD)
        .border(1.0, if active { accent.alpha(0.55) } else { BORDER })
        .shadow(1.0, 4.0, Color::srgb(0x1e2a34).alpha(0.07))
        .clip_rounded(3.0)
        .child(panel_strip(
            if is_od { "OD · RIGHT EYE" } else { "OS · LEFT EYE" },
            Some(right),
        ))
        .child(col().w_full().min_w(0.0).padding(8.0).gap(4.0).child(body))
}

fn vision_stage(s: &AppState, cx: &Cx<AppState>, m: &Metrics) -> El {
    let cw = m.center_w;
    let two_col = cw >= 620.0;
    let scene_w = if two_col {
        ((cw - 8.0) * 0.44).clamp(260.0, 330.0)
    } else {
        (cw - 20.0).max(200.0)
    };
    let (m_od, m_os) = match visible(s).map(|f| f.maps.metrics) {
        Some((od, os, _)) => (Some(od), Some(os)),
        None => (None, None),
    };
    let top = if two_col {
        let scene_col = col().w(scene_w).min_w(0.0).gap(8.0).child(scene_card(s, cx, scene_w - 20.0, m.w < 860.0));
        let side_col = col().grow(1.0).min_w(0.0).gap(8.0).child(controls_card(s)).child(metrics_card(s));
        row().w_full().gap(8.0).items_start().child(scene_col).child(side_col)
    } else {
        col()
            .w_full()
            .gap(8.0)
            .child(scene_card(s, cx, scene_w.min(SCENE_W as f32), m.w < 860.0))
            .child(controls_card(s))
            .child(metrics_card(s))
    };
    let side_by_side_perim = cw >= 660.0;
    let map_w = if side_by_side_perim { (cw - 8.0) / 2.0 } else { cw };
    let perim = if side_by_side_perim { row().items_start() } else { col() }
        .w_full()
        .gap(8.0)
        .child(perimetry_card(s, MonocularEye::OD, m_od, map_w))
        .child(perimetry_card(s, MonocularEye::OS, m_os, map_w));
    let content = col()
        .w_full()
        .padding(0.0)
        .gap(8.0)
        .child(top)
        .child(perim)
        .child(
            note(
                "Perimetry-style maps show visual-field degrees (x right, y up; ±100° × ±90°). OD blind spot at ~+15° temporal, OS at ~−15°. Every map is illustrative model output — not clinical perimetry.",
                MUTED,
            )
            .padding(2.0),
        );
    let workspace = col()
        .key("vision-scroll")
        .absolute(m.center_x, 8.0)
        .w(cw)
        .h(m.panel_h())
        .scroll(ScrollSpec { stick_bottom: false })
        .child(content);
    el()
        .key("vision-workspace")
        .w_full()
        .h_full()
        .fill(BG)
        .child(workspace)
}

/* -------------------------------------------------------------------------- */
/* Right scenario detail                                                      */
/* -------------------------------------------------------------------------- */

fn vision_right(s: &AppState, m: &Metrics) -> El {
    if !m.right_open {
        return panel_rail(m.right_rail_x(), 8.0, "Open scenario detail", false);
    }
    let sc = s.scenario();
    let colr = evidence_color(sc.tier);
    let mut caveats = col().w_full().gap(4.0);
    for c in sc.caveats {
        caveats = caveats.child(bullet(*c, GOLD));
    }
    let mut tests = col().w_full().gap(4.0);
    for t in sc.next_tests {
        tests = tests.child(bullet(*t, ACCENT));
    }
    let mut content = col()
        .w_full()
        .gap(8.0)
        .child(panel_head("VISION LAB", "Scenario detail"))
        .child(
            col()
                .w_full()
                .gap(4.0)
                .child(row().w_full().gap(6.0).center_y().child(badge(sc.tier.label(), colr)))
                .child(txt(sc.title, 14.0, 650.0, TEXT).w_full().wrap()),
        )
        .child(lead(sc.summary))
        .child(
            col()
                .w_full()
                .gap(3.0)
                .child(block_title("MECHANISM"))
                .child(para(sc.mechanism, 10.5, PANEL_TEXT)),
        )
        .child(
            col()
                .w_full()
                .gap(4.0)
                .padding(8.0)
                .radius(2.0)
                .fill(GOLD_BG.alpha(0.7))
                .border(1.0, GOLD.alpha(0.25))
                .child(block_title("CAVEATS & UNCERTAINTY"))
                .child(caveats),
        );
    if !sc.next_tests.is_empty() {
        content = content.child(col().w_full().gap(4.0).child(block_title("WHAT WOULD TEST IT")).child(tests));
    }
    content = content
        .child(note(
            format!("Evidence tier: {} · educational model, not a diagnosis.", sc.tier.label()),
            colr,
        ))
        .child(button("Inspect this scenario in 3D Atlas →", false, |s: &mut AppState| {
            s.micro = false;
            s.set_mode(Mode::Atlas);
        }))
        .child(rule_line())
        .child(block_title("PLAYBACK & MODEL"))
        .child(para("For timed episodes, use Play to run the clock and the slider to scrub time. Speed cycles 0.5× / 1× / 2× / 4×. Switching to Case or Optics pauses playback.", 11.0, MUTED))
        .child(para("The field engine runs natively in Rust and is shared by the scene, the perimetry maps, the metrics and the marks on the retina and visual cortex in the 3D view.", 10.0, MUTED));
    let _ = scenario_by_id;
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
        "SCENARIO DETAIL",
        Some(badge("field engine", MUTED)),
        Some(false),
        body,
    )
}

pub fn panels(s: &AppState, cx: &mut Cx<AppState>, m: &Metrics) -> (El, El, El) {
    (vision_left(s, m), vision_stage(s, cx, m), vision_right(s, m))
}

pub fn _scene_dims() -> (usize, usize) {
    (SCENE_W, SCENE_H)
}
