//! Ported engine/scenario tests plus regression tests for the review findings fixed in the Rust
//! rewrite (binocular crescent fusion, deterministic calibration, scenario invariants).

use oculum_vision::*;

fn raw_model(eye: MonocularEye) -> FieldModel {
    let mut m = FieldModel::empty("test", eye, 2026.0);
    m.include_blind_spot = false;
    m
}

#[test]
fn baseline_tables_and_calibration() {
    assert_eq!(BASELINE_OD.len(), 12);
    assert_eq!(BASELINE_OS.len(), 7);
    let mut prev_od = -1.0;
    let mut prev_os = -1.0;
    for y in [2014.0, 2016.0, 2018.0, 2020.0, 2022.0, 2024.0, 2025.0, 2026.0] {
        let od = field_metrics(&make_baseline_model(MonocularEye::OD, y), 0.0);
        let os = field_metrics(&make_baseline_model(MonocularEye::OS, y), 0.0);
        assert!(od.central30_loss_pct >= prev_od - 1e-9);
        assert!(os.central30_loss_pct >= prev_os - 1e-9);
        prev_od = od.central30_loss_pct;
        prev_os = os.central30_loss_pct;
        if y >= 2016.0 {
            assert!(od.central30_loss_pct > os.central30_loss_pct);
        }
    }
    let od_final = field_metrics(&make_baseline_model(MonocularEye::OD, 2026.0), 0.0);
    let os_final = field_metrics(&make_baseline_model(MonocularEye::OS, 2026.0), 0.0);
    assert!((7.5..8.5).contains(&od_final.central30_loss_pct), "OD={}", od_final.central30_loss_pct);
    assert!((2.4..3.2).contains(&os_final.central30_loss_pct), "OS={}", os_final.central30_loss_pct);
    assert_eq!(od_final.lesion_count, 12);
    assert_eq!(os_final.lesion_count, 7);
    assert!(od_final.full_field_loss_pct < od_final.central30_loss_pct);
    let od_2024 = field_metrics(&make_baseline_model(MonocularEye::OD, 2024.0), 0.0);
    assert_eq!(od_2024.lesion_count, 10);
    assert!(od_final.central30_loss_pct > od_2024.central30_loss_pct);
    for s in BASELINE_OD.iter().chain(BASELINE_OS.iter()) {
        let blind = blind_spot_for(if s.id.starts_with("od") { MonocularEye::OD } else { MonocularEye::OS });
        assert!(s.center.x.hypot(s.center.y) > 3.0);
        if s.id == "od-2025" {
            // The mid-2025 event is an enlargement of the right eye's physiological blind spot.
            assert!((s.center.x - blind.x).hypot(s.center.y - blind.y) < 0.5);
            assert!(s.rx > BLIND_SPOT_RX && s.ry > BLIND_SPOT_RY);
        } else {
            assert!((s.center.x - blind.x).hypot(s.center.y - blind.y) > 6.0);
        }
    }
    // Enlarged blind spot in 2026 but not in 2024: a point just outside the normal blind spot.
    let edge = (15.0 + BLIND_SPOT_RX + 1.2, -1.5);
    assert!(evaluate_field(&make_baseline_model(MonocularEye::OD, 2024.0), edge.0, edge.1, 0.0).transmission > 0.9);
    assert!(evaluate_field(&make_baseline_model(MonocularEye::OD, 2026.0), edge.0, edge.1, 0.0).transmission < 0.2);
    assert!(evaluate_field(&make_baseline_model(MonocularEye::OD, 2026.0), 0.0, 0.0, 0.0).transmission > 0.9);
}

#[test]
fn monocular_crescent_defect_survives_binocular_fusion() {
    let os = raw_model(MonocularEye::OS);
    let mut od = raw_model(MonocularEye::OD);
    od.scotomas.push(Scotoma::simple("crescent", 80.0, 0.0, 4.0, 4.0, 1.0, 0.5));
    let sample = evaluate_field(&od, 80.0, 0.0, 0.0);
    assert!(sample.in_field);
    assert!(sample.transmission < 0.05);
    assert!(!evaluate_field(&os, 80.0, 0.0, 0.0).in_field);
    let both = evaluate_binocular(&od, &os, 80.0, 0.0, 0.0);
    assert!(both.in_field);
    assert!(both.transmission < 0.05, "crescent defect was erased: {}", both.transmission);
    let m = binocular_metrics(&od, &os, 0.0);
    assert!(m.full_field_loss_pct > 0.1, "binocular metrics hide crescent: {}", m.full_field_loss_pct);
}

#[test]
fn vasospasm_episode_peaks_then_leaves_residual() {
    let mut m = raw_model(MonocularEye::OD);
    m.vasospasm = Some(VasospasmDynamics {
        center: Vec2::new(7.5, 3.0),
        rx: 3.2,
        ry: 2.6,
        duration_sec: 600.0,
        shimmer: 1.05,
        flash: 0.8,
        leaves_permanent: true,
        residual_radius_deg: Some(0.8),
        residual_depth: Some(0.88),
    });
    let peak = evaluate_field(&m, 7.5, 3.0, 180.0);
    assert!(peak.transmission < 0.15);
    let rim = evaluate_field(&m, 9.4, 3.0, 180.0);
    assert!(rim.glow > 0.15, "rim glow={}", rim.glow);
    let late = evaluate_field(&m, 7.5, 3.0, 595.0);
    assert!(late.transmission < 0.35 && late.transmission > 0.05, "late={}", late.transmission);
    let far = evaluate_field(&m, 30.0, 20.0, 595.0);
    assert!((far.transmission - 1.0).abs() < 0.01);
    assert!(evaluate_field(&m, 7.5, 3.0, 0.0).transmission > 0.9);
    let flash = evaluate_field(&m, 7.5, 3.0, 16.0);
    assert!(flash.glow > 0.3);
    assert!(flash.transmission > 0.4);
}

#[test]
fn aura_is_homonymous_grows_and_resolves_tia_persists() {
    let mk = |eye: MonocularEye, mode: AuraMode| {
        let mut m = raw_model(eye);
        m.aura = Some(AuraDynamics {
            mode,
            side: Side::Right,
            start_radius_deg: 3.0,
            cortical_speed_mm_per_min: 3.0,
            max_radius_deg: 88.0,
            macular_sparing_deg: None,
        });
        m
    };
    let m = mk(MonocularEye::OD, AuraMode::Aura);
    let dynamics = m.aura.unwrap();

    // Cortical magnification: constant cortical speed → accelerating field border.
    let r = |t_min: f64| aura_border_radius_deg(&dynamics, t_min);
    assert!((r(0.0) - 3.0).abs() < 1e-9);
    let k = 3.0 / CORTICAL_MAGNIFICATION_K_MM;
    let expected10 = (3.0 + CORTICAL_MAGNIFICATION_E2_DEG) * (k * 10.0).exp() - CORTICAL_MAGNIFICATION_E2_DEG;
    assert!((r(10.0) - expected10).abs() < 1e-9);
    let early_speed = r(2.0) - r(0.0);
    let late_speed = r(12.0) - r(10.0);
    assert!(late_speed > 4.0 * early_speed, "border should accelerate: {early_speed} vs {late_speed}");
    assert!((r(60.0) - 88.0).abs() < 1e-9, "capped at max radius");
    // Published speed and magnification: 0.65 deg/min at 3 deg, the edge of the field after 18 min.
    assert!(((r(0.1) - r(0.0)) / 0.1 - 0.65).abs() < 0.02);
    assert!(r(17.0) < 88.0 && r(18.5) >= 88.0);

    let t = 10.0 * 60.0;
    for eye in [MonocularEye::OD, MonocularEye::OS] {
        let mm = mk(eye, AuraMode::Aura);
        assert!(evaluate_field(&mm, 12.0, 0.0, t).transmission < 0.5);
        assert!((evaluate_field(&mm, -12.0, 0.0, t).transmission - 1.0).abs() < 1e-5);
        assert!(evaluate_field(&mm, -12.0, 0.0, t).glow < 1e-6);
    }
    let t5 = 5.0 * 60.0;
    let t10 = 10.0 * 60.0;
    let t12 = 12.0 * 60.0;
    let t20 = 20.0 * 60.0;
    // The scintillating border sits near E(12 min) (allowing for the zig-zag modulation).
    let r12 = r(12.0);
    let border_glow = (0..=40)
        .map(|i| evaluate_field(&m, r12 - 2.0 + 0.1 * f64::from(i), 0.0, t12).glow)
        .fold(0.0_f64, f64::max);
    assert!(border_glow > 0.2, "border glow={border_glow}");
    // Negative scotoma behind the front early on, recovering from fixation outward later.
    assert!(evaluate_field(&m, 4.0, 0.0, t5).transmission < 0.2);
    assert!(evaluate_field(&m, 4.0, 0.0, t20).transmission > 0.95);
    assert!(evaluate_field(&m, 1.0, 0.0, t5).transmission > 0.99, "the wave starts at 3 deg and runs outwards");
    assert!(evaluate_field(&m, 60.0, 0.0, t20).transmission < 0.4);
    assert!(evaluate_field(&m, 25.0, 0.0, t5).transmission > 0.9);
    let resolved = evaluate_field(&m, 12.0, 0.0, 45.0 * 60.0);
    assert!(resolved.transmission > 0.95);
    assert!(resolved.glow < 0.05);
    assert!(field_metrics(&m, t10).central30_loss_pct > field_metrics(&m, t5).central30_loss_pct);
    // Front has left the field by ~20 min, so no scintillation remains.
    assert!(aura_front_visibility(&dynamics, 30.0) < 0.05);

    for eye in [MonocularEye::OD, MonocularEye::OS] {
        let tia = mk(eye, AuraMode::Tia);
        let affected = evaluate_field(&tia, 20.0, 5.0, 1200.0);
        let unaffected = evaluate_field(&tia, -20.0, 5.0, 1200.0);
        assert!(affected.transmission < 0.1);
        assert_eq!(affected.glow, 0.0);
        assert!((unaffected.transmission - 1.0).abs() < 1e-5);
        assert!(evaluate_field(&tia, 20.0, 5.0, 36000.0).transmission < 0.1);
    }
}

#[test]
fn scenario_catalog_invariants() {
    use oculum_content::{Registry, catalogue, tr};
    use oculum_vision::pack::{ScenarioDef, TierDef};

    let errors = Registry::embedded().check();
    assert!(errors.is_empty(), "{errors:?}");
    let defs = catalogue::<ScenarioDef>();
    let tiers = catalogue::<TierDef>();
    assert!(defs.errors().is_empty(), "{:?}", defs.errors());
    assert!(tiers.errors().is_empty(), "{:?}", tiers.errors());
    assert_eq!(defs.iter().map(|d| d.key.as_str()).collect::<Vec<_>>(), SCENARIO_IDS);
    assert_eq!(SCENARIO_IDS, oculum_core::VISION_SCENARIOS);
    assert_eq!(tiers.iter().map(|d| d.key.as_str()).collect::<Vec<_>>(), ScenarioTier::ALL.map(ScenarioTier::as_str));
    for (index, id) in ScenarioId::ALL.into_iter().enumerate() {
        assert_eq!(scenario_index(id), index);
        assert_eq!(scenario_by_id(id).id, id);
        let def = defs.get(id.as_str()).unwrap();
        assert!(tiers.get(def.tier.as_str()).is_some());
        assert!(def.anatomy.iter().all(|a| oculum_core::structure(a).is_some()));
        let keys: &[&str] = match id {
            ScenarioId::Baseline => &["accumulating", "new-blind-spot-2025", "new-scotoma-2026"],
            ScenarioId::Vasospasm => &["onset", "peak", "resolution", "resolving", "residual"],
            ScenarioId::MigraineAura => &["tia", "onset", "spreading", "recovery", "resolved"],
            _ => &["frame"],
        };
        assert_eq!(def.captions.iter().map(|c| c.key.as_str()).collect::<Vec<_>>(), keys);
        assert!(def.captions.iter().all(|c| !tr(&c.text).is_empty()));
        for aura_mode in [AuraMode::Aura, AuraMode::Tia] {
            let opts = ScenarioFrameOptions { aura_mode, ..Default::default() };
            for t in [0., 120., 400., 530., 600., 1200., 2025.5, 2026., 2400.] {
                let f = frame_for_scenario(id, t, &opts);
                assert!(def.captions.iter().any(|c| tr(&c.text) == f.caption), "{id}: {}", f.caption);
            }
        }
    }
    assert_eq!(scenarios().len(), SCENARIO_IDS.len());
    let ids: Vec<&str> = scenarios().iter().map(|s| s.id.as_str()).collect();
    for id in SCENARIO_IDS {
        assert!(ids.contains(&id), "missing {id}");
    }
    for s in scenarios() {
        assert!(s.anatomy.iter().all(|a| oculum_core::STRUCTURE_IDS.contains(a)), "{:?}", s.id);
        assert!(!s.caveats.is_empty());
        assert!(s.time.min <= s.time.default_t && s.time.default_t <= s.time.max);
        assert!(s.tier.label().len() > 2);
    }
}

#[test]
fn scenario_frames_behave() {
    let baseline = scenario_by_id(ScenarioId::Baseline);
    let f14 = compute_scenario_frame(ScenarioId::Baseline, 2014.0, &baseline.time, &ScenarioFrameOptions::default());
    let f26 = compute_scenario_frame(ScenarioId::Baseline, 2026.0, &baseline.time, &ScenarioFrameOptions::default());
    assert!(field_metrics(&f26.od, 0.0).central30_loss_pct > field_metrics(&f14.od, 0.0).central30_loss_pct);
    assert!(f26.overlay(MonocularEye::OD).marks.len() == 12 && f14.overlay(MonocularEye::OD).marks.is_empty());
    assert_eq!(f26.overlay(MonocularEye::OS).marks.len(), 7);
    assert!(f26.time_label.contains("2026"));

    let vaso = scenario_by_id(ScenarioId::Vasospasm);
    let peak = compute_scenario_frame(ScenarioId::Vasospasm, 180.0, &vaso.time, &ScenarioFrameOptions::default());
    let late = compute_scenario_frame(ScenarioId::Vasospasm, 600.0, &vaso.time, &ScenarioFrameOptions::default());
    assert_eq!(peak.overlay(MonocularEye::OD).vessel.unwrap().state, VesselState::Narrowed);
    assert!(peak.overlay(MonocularEye::OS).vessel.is_none() && late.overlay(MonocularEye::OD).vessel.is_none());
    assert!(field_metrics(&peak.od, 180.0).central30_loss_pct > field_metrics(&late.od, 600.0).central30_loss_pct);
    assert!(late.caption.to_lowercase().contains("residual"));
    let os_opts = ScenarioFrameOptions { eye: Some(MonocularEye::OS), ..Default::default() };
    let os_peak = compute_scenario_frame(ScenarioId::Vasospasm, 180.0, &vaso.time, &os_opts);
    assert!(os_peak.os.vasospasm.is_some());
    assert!(os_peak.od.vasospasm.is_none());
    assert!(os_peak.overlay(MonocularEye::OS).vessel.is_some() && os_peak.overlay(MonocularEye::OD).marks.is_empty());
    assert!(evaluate_field(&os_peak.os, -7.5, 3.0, 180.0).transmission < 0.2);
    assert!(evaluate_field(&os_peak.os, 30.0, 20.0, 180.0).transmission > 0.85);

    let aura = scenario_by_id(ScenarioId::MigraineAura);
    let aura_f = compute_scenario_frame(ScenarioId::MigraineAura, 900.0, &aura.time, &ScenarioFrameOptions { aura_mode: AuraMode::Aura, ..Default::default() });
    let tia_f = compute_scenario_frame(ScenarioId::MigraineAura, 900.0, &aura.time, &ScenarioFrameOptions { aura_mode: AuraMode::Tia, ..Default::default() });
    let aura_metrics = field_metrics(&aura_f.od, 900.0);
    let tia_metrics = field_metrics(&tia_f.od, 900.0);
    assert!(aura_metrics.peak_glow > 0.2);
    assert!(tia_metrics.peak_glow < 0.2);
    assert!(aura_metrics.peak_glow > tia_metrics.peak_glow + 0.2);
    assert!(tia_metrics.central30_loss_pct > aura_metrics.central30_loss_pct);
    assert_eq!(tia_f.cortex.unwrap().mode, AuraMode::Tia);
    assert_eq!(aura_f.cortex.unwrap().hemisphere, Side::Left, "the right half-field lies in the left cortex");
}

#[test]
fn field_locations_match_vessels_and_labels() {
    // Vasospasm: superior paracentral field patch ↔ inferior retina ↔ inferotemporal arteriole.
    let vaso = scenario_by_id(ScenarioId::Vasospasm);
    let peak = compute_scenario_frame(ScenarioId::Vasospasm, 180.0, &vaso.time, &ScenarioFrameOptions::default());
    let v = peak.od.vasospasm.unwrap();
    assert!(v.center.y > 0.0, "patch must be in the superior field");
    assert_eq!(peak.vessels[0].unwrap().artery, RetinalArtery::InferiorTemporal);

    // Susac OS: superotemporal artery ↔ inferonasal field (OS nasal = +x), below the raphe.
    let susac = scenario_by_id(ScenarioId::Susac);
    let f = compute_scenario_frame(ScenarioId::Susac, 0.0, &susac.time, &ScenarioFrameOptions::default());
    let mut os = f.os.clone();
    os.scotomas.clear();
    os.haze = 0.0;
    os.include_blind_spot = false;
    assert!(evaluate_field(&os, 15.0, -20.0, 0.0).transmission < 0.3, "inferonasal OS field should be lost");
    assert!(evaluate_field(&os, -30.0, -20.0, 0.0).transmission > 0.95, "inferotemporal OS field spared");
    assert!(evaluate_field(&os, 15.0, 10.0, 0.0).transmission > 0.95, "superior OS field spared (raphe)");
    assert!(f.os.sectors[0].label.unwrap().contains("Inferonasal field"));
    assert_eq!(f.vessels[1].unwrap().artery, RetinalArtery::SuperiorTemporal);
    assert_eq!(f.vessels[0].unwrap().artery, RetinalArtery::InferiorNasal);
    // Susac OD: inferonasal artery, so superior temporal field. Everything else is spared.
    let mut od = f.od.clone();
    od.scotomas.clear();
    od.haze = 0.0;
    od.include_blind_spot = false;
    assert!(evaluate_field(&od, 32.0, 18.0, 0.0).transmission < 0.3, "superotemporal OD field should be lost");
    for (x, y) in [(-20.0, 18.0), (32.0, -20.0), (-20.0, -18.0), (0.0, 0.0)] {
        assert!(evaluate_field(&od, x, y, 0.0).transmission > 0.95, "({x}, {y}) spared");
    }

    // Baseline labels name the FIELD side: OS temporal is −x, nasal is +x.
    for s in BASELINE_OS.iter().chain(BASELINE_OD.iter()) {
        let label = s.label.unwrap();
        let od = s.id.starts_with("od");
        let temporal_x = if od { s.center.x > 0.0 } else { s.center.x < 0.0 };
        if label.contains("temporal") {
            assert!(temporal_x, "{} labelled temporal at x={}", s.id, s.center.x);
        }
        if label.contains("nasal") {
            assert!(!temporal_x, "{} labelled nasal at x={}", s.id, s.center.x);
        }
    }

    // Mitochondrial (MIDD) model is a perifoveal ring sparing fixation, not a cecocentral scotoma.
    let mito = scenario_by_id(ScenarioId::Mitochondrial);
    let m = compute_scenario_frame(ScenarioId::Mitochondrial, mito.time.default_t, &mito.time, &ScenarioFrameOptions::default());
    assert!(!m.od.rings.is_empty());
    assert!(evaluate_field(&m.od, 0.3, 0.2, 0.0).transmission > evaluate_field(&m.od, 4.5, 0.2, 0.0).transmission);
}

#[test]
fn every_scenario_builds_and_accumulations_move_monotonically() {
    for s in scenarios() {
        let f = compute_scenario_frame(s.id, s.time.default_t, &s.time, &ScenarioFrameOptions::default());
        let od = field_metrics(&f.od, s.time.default_t);
        let os = field_metrics(&f.os, s.time.default_t);
        assert!(od.central30_loss_pct.is_finite() && (0.0..=100.0).contains(&od.central30_loss_pct));
        assert!(os.central30_loss_pct.is_finite() && (0.0..=100.0).contains(&os.central30_loss_pct));
        assert!(f.caption.len() > 20);
        if s.id == ScenarioId::Susac {
            assert!(!f.od.sectors.is_empty() && !f.os.sectors.is_empty());
        }
        if s.id == ScenarioId::Immune {
            assert!(binocular_metrics(&f.od, &f.os, s.time.default_t).central30_loss_pct > 0.0);
        }
    }
    let immune = scenario_by_id(ScenarioId::Immune);
    let early = compute_scenario_frame(ScenarioId::Immune, 2015.5, &immune.time, &ScenarioFrameOptions::default());
    let late = compute_scenario_frame(ScenarioId::Immune, 2026.0, &immune.time, &ScenarioFrameOptions::default());
    assert!(field_metrics(&late.od, 0.0).central30_loss_pct > field_metrics(&early.od, 0.0).central30_loss_pct);
    let mito = scenario_by_id(ScenarioId::Mitochondrial);
    let morning = compute_scenario_frame(ScenarioId::Mitochondrial, 3600.0, &mito.time, &ScenarioFrameOptions::default());
    let evening = compute_scenario_frame(ScenarioId::Mitochondrial, 75600.0, &mito.time, &ScenarioFrameOptions::default());
    assert!(field_metrics(&evening.od, 75600.0).central30_loss_pct > field_metrics(&morning.od, 3600.0).central30_loss_pct);
}
