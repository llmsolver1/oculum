use super::*;
use oculum_vision::{EyeOverlay, MonocularEye};

fn overlay_sent(s: &AppState) -> EyeOverlay {
    EyeOverlay::unpack(params(s, 1.6, 0)[36..].try_into().unwrap())
}

/// Value of a WGSL constant.
fn wgsl_const(name: &str) -> f64 {
    let line = EYE_WGSL.lines().find(|l| l.starts_with(&format!("const {name}: f32 ="))).unwrap();
    line.split('=').nth(1).unwrap().trim().trim_end_matches(';').parse().unwrap()
}

/// MATH-2 and MATH-3: the shader had its own lesions. Now moving an engine lesion moves the 3D one.
#[test]
fn the_shader_receives_the_engine_s_lesions_for_the_chosen_eye() {
    let mut s = AppState::new();
    for id in ScenarioId::ALL {
        s.set_scenario(id);
        for eye in [MonocularEye::OD, MonocularEye::OS] {
            s.set_scenario_eye(eye);
            for t in [s.scenario().time.min, s.scenario().time.default_t, s.scenario().time.max] {
                s.set_scenario_t(t);
                let engine = scenario_frame(&s).overlay(eye);
                let drawn = overlay_sent(&s);
                assert_eq!(engine.marks.len(), drawn.marks.len(), "{id} {eye:?}");
                for (a, b) in engine.marks.iter().zip(&drawn.marks) {
                    assert!((a.centre.x - b.centre.x).hypot(a.centre.y - b.centre.y) < 0.3, "{id}: {a:?} {b:?}");
                }
            }
        }
    }
    s.set_scenario(ScenarioId::Baseline);
    s.set_scenario_t(2026.0);
    s.set_scenario_eye(MonocularEye::OD);
    let right = overlay_sent(&s);
    s.set_scenario_eye(MonocularEye::OS);
    let left = overlay_sent(&s);
    assert_eq!((right.marks.len(), left.marks.len()), (12, 7));
}

/// The shader reads the bit layout that `EyeOverlay::pack` writes, and draws no lesion of its own.
#[test]
fn the_shader_has_no_lesion_table() {
    let body = EYE_WGSL.split("fn oc_retina_color(").nth(1).unwrap().split("\n}\n").next().unwrap();
    let by_scenario = |w: &str| w == "scen" || w == "scenario";
    assert!(!body.split(|c: char| !c.is_alphanumeric()).any(by_scenario), "no per-scenario drawing on the retina");
    assert!(!body.contains("u(23u)") && !body.contains("u(24u)"));
    assert!(body.contains("oc_overlay(base, q_in"));
    // One mark at a known place, read with the offsets written in the shader.
    let mark = |x: f64, y: f64| oculum_vision::RetinalMark {
        centre: oculum_vision::Vec2::new(x, y),
        shape: oculum_vision::MarkShape::Ellipse { a: 1.0, b: 0.5, angle_deg: 45.0 },
        tone: oculum_vision::MarkTone::Inflamed,
        strength: 1.0,
    };
    let words = EyeOverlay { marks: vec![mark(1.0, 2.0), mark(-3.0, 0.5)], ..Default::default() }.pack();
    let word = |i: usize| (words[i].to_bits() & 0x1fff_ffff) | (words[i].to_bits() >> 31) << 29;
    let bits = |at: usize, count: usize| {
        let mut v = word(at / 30) >> (at % 30);
        if at % 30 + count > 30 {
            v |= word(at / 30 + 1) << (30 - at % 30);
        }
        f64::from(v & ((1 << count) - 1))
    };
    let offsets = ["at, 2u", "at + 2u, 2u", "at + 4u, 10u", "at + 14u, 10u", "at + 24u", "at + 31u", "at + 38u, 7u", "at + 45u, 5u"];
    assert!(offsets.iter().all(|o| EYE_WGSL.contains(o)), "field offsets");
    assert!(EYE_WGSL.contains("18u + 50u * i") && EYE_WGSL.contains("- 512.0) * 0.025"));
    for (i, (x, y)) in [(1.0, 2.0), (-3.0, 0.5)].into_iter().enumerate() {
        let at = 18 + 50 * i;
        assert_eq!((bits(at, 2), bits(at + 2, 2), bits(at + 45, 5)), (0.0, 2.0, 31.0));
        assert!(((bits(at + 4, 10) - 512.0) * 0.025 - x).abs() < 0.013);
        assert!(((bits(at + 14, 10) - 512.0) * 0.025 - y).abs() < 0.013);
        assert!((20.0 * (bits(at + 24, 7) / 127.0).powi(2) - 1.0).abs() < 0.04);
        assert!((180.0 * bits(at + 38, 7) / 128.0 - 45.0).abs() < 1.0);
    }
}

#[test]
fn the_wave_on_the_cortex_follows_the_engine_s_constants() {
    use oculum_vision::*;
    let start = cortical_mm(3.0);
    assert!((wgsl_const("OC_CSD_START") - start).abs() < 0.01);
    assert_eq!(wgsl_const("OC_CSD_LAG"), AURA_RECOVERY_LAG_MIN * AURA_SPEED_MM_PER_MIN);
    assert_eq!(wgsl_const("OC_CSD_RISE"), AURA_RISE_MM);
    assert_eq!(wgsl_const("OC_CSD_RECOVER"), AURA_RECOVER_MM);
    assert_eq!(wgsl_const("OC_CSD_BAND"), AURA_BAND_MM);
    let mut s = AppState::new();
    s.set_scenario(ScenarioId::MigraineAura);
    s.set_scenario_t(600.0);
    let p = params(&s, 1.6, 0);
    assert!((f64::from(p[24]) - (start + 30.0)).abs() < 0.01, "10 min at 3 mm/min");
    assert_eq!((p[27], p[28]), (0.0, 1.0), "aura of the right half-field: left hemisphere");
    s.set_aura_side(Side::Left);
    s.set_aura_mode(AuraMode::Tia);
    let p = params(&s, 1.6, 0);
    assert_eq!((p[26], p[27], p[28]), (1.0, 1.0, -1.0));
    s.set_scenario(ScenarioId::Baseline);
    let p = params(&s, 1.6, 0);
    assert_eq!((p[24], p[26]), (0.0, 0.0), "no cortical event");
}

fn state(accommodation: f32, light: f32) -> AppState {
    let mut s = AppState::new();
    s.set_accommodation(accommodation);
    s.light = light;
    s
}

/// The Optics Lab, the 3D view and its labels start from one lens.
#[test]
fn the_slider_means_the_same_dioptres_everywhere() {
    for accommodation in [0.0, 0.35, 1.0] {
        let s = state(accommodation, 0.5);
        let front = front_eye(&s);
        assert!((front.accommodation_d - f64::from(accommodation) * crate::state::MAX_ACCOMMODATION_D).abs() < 1e-6);
        let traced = s.optics_trace();
        let apex = traced.arcs[2].surface.z;
        assert!((oculum_optics::front::CORNEAL_APEX_Z - apex - front.lens.apex_z).abs() < 1e-6);
        assert_eq!(params(&s, 1.6, 0)[13], accommodation);
    }
}

/// Labels stood on the old lens and iris, and did not follow the sliders.
#[test]
fn labels_follow_the_front_of_the_eye() {
    let mut cfg = section_cfg_for(&AppState::new());
    cfg.target[1] = 0.0;
    for (accommodation, light) in [(0.0, 0.0), (0.0, 1.0), (1.0, 0.0), (1.0, 1.0)] {
        let front = front_eye(&state(accommodation, light));
        let at = |id: &str| section_anchor(id, &cfg, &front).map(|[x, y, z]| (f64::from(x.hypot(y)), f64::from(z))).expect(id);
        let (r, z) = at("lens");
        assert!(z < front.lens.surface_z(r, true) && z > front.lens.surface_z(r, false));
        let (r, z) = at("iris");
        assert!(z > front.iris.back_z(r) && z < front.iris.front_z(r));
        let (r, z) = at("cornea");
        assert!((z - front.cornea_z(r, true)).abs() < 1e-3);
        let (r, z) = at("ciliary-processes");
        assert!(r < front.ring_radius && r > front.lens.equator_radius, "{r}, {z}");
        let (r, z) = at("zonules");
        assert!((r - front.fibres[0].middle[0]).abs() + (z - front.fibres[0].middle[1]).abs() < 1e-3);
        for id in ["scleral-spur", "trabecular-meshwork", "schlemms-canal", "ciliary-muscle", "pars-plana", "ora-serrata"] {
            at(id);
            assert!(anchor_for(id, 0.0, &front).is_some() && section_color(id).is_some(), "{id}");
        }
    }
}

#[test]
fn every_entry_point_reads_the_slider_before_it_draws() {
    use crate::picking::shader;
    for (name, source, body) in [
        ("tiles", shader::tiles(EYE_WGSL, false), "fn oc_pixel("),
        ("preview", shader::tiles(PREVIEW_WGSL, true), "fn preview_hit("),
        ("picking", shader::source(EYE_WGSL, false), "fn pick("),
    ] {
        let body = source.split(body).nth(1).unwrap();
        let setup = body.find("oc_front_setup();").unwrap_or(usize::MAX);
        let used = ["oc_map(", "oc_render(", "oc_lens_sd(", "oc_iris_hit("].iter().filter_map(|f| body.find(f)).min().unwrap();
        assert!(setup < used, "{name}");
    }
}

/// Structure ids are bits in four floats and a byte in the ID plane.
#[test]
fn every_structure_has_its_visibility_bit() {
    let s = AppState::new();
    let p = params(&s, 1.6, 0);
    let bits = (p[20] as u64) | (p[21] as u64) << 14 | (p[29] as u64) << 28;
    for (i, id) in oculum_core::STRUCTURE_IDS.iter().enumerate() {
        assert_eq!(bits >> i & 1 == 1, s.structure_visible(id), "{id}");
    }
}
