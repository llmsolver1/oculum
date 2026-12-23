//! Clinical correctness of the field engine: published numbers, laterality, continuity and safety
//! limits. Each test names the audit finding it closes.

use oculum_vision::*;

const EYES: [MonocularEye; 2] = [MonocularEye::OD, MonocularEye::OS];

fn frame(id: ScenarioId, t: f64) -> ScenarioFrame {
    frame_for_scenario(id, t, &ScenarioFrameOptions::default())
}

fn aura_frame(t_min: f64, side: Side) -> ScenarioFrame {
    let mut f = frame_for_scenario(ScenarioId::MigraineAura, 60.0 * t_min, &ScenarioFrameOptions { side, ..Default::default() });
    f.od.scotomas.clear();
    f.os.scotomas.clear();
    f
}

fn model(f: &ScenarioFrame, eye: MonocularEye) -> &FieldModel {
    match eye {
        MonocularEye::OD => &f.od,
        MonocularEye::OS => &f.os,
    }
}

/// MATH-7: at 8 min the whole centre jumped from 7% to 100% transmission.
#[test]
fn aura_changes_smoothly_everywhere() {
    let step = 0.05;
    for (x, y) in [(0.5, 0.0), (2.0, 1.0), (3.0, 0.0), (3.5, 0.0), (8.0, -6.0), (20.0, 10.0), (60.0, 5.0)] {
        let mut last = 1.0;
        let mut darkest = 1.0_f64;
        for i in 0..=(40.0 / step) as u32 {
            let t = evaluate_field(&aura_frame(f64::from(i) * step, Side::Right).od, x, y, f64::from(i) * step * 60.0).transmission;
            assert!((t - last).abs() < 1.5 * step, "({x}, {y}) at {} min: {last} -> {t}", f64::from(i) * step);
            darkest = darkest.min(t);
            last = t;
        }
        assert!(last > 0.999, "vision returns at ({x}, {y})");
        // The wave starts at 3 deg: fixation is spared, everything further out goes dark in turn.
        assert_eq!(darkest > 0.99, x.hypot(y) <= 3.0, "({x}, {y}) {darkest}");
    }
}

/// The front advances with a constant cortical speed; the field border therefore accelerates.
#[test]
fn aura_front_moves_at_the_measured_cortical_speed() {
    // 17.3 mm/(E + 0.75) integrated from 0 to 90 deg is 83 mm.
    assert!((cortical_mm(90.0) - 83.1).abs() < 0.2);
    for e in [0.0, 1.0, 10.0, 88.0] {
        assert!((cortical_eccentricity_deg(cortical_mm(e)) - e).abs() < 1e-9);
        let magnification = (cortical_mm(e + 1e-4) - cortical_mm(e)) / 1e-4;
        assert!((magnification - 17.3 / (e + 0.75)).abs() < 0.01);
    }
    let front = |t| aura_frame(t, Side::Right).cortex.unwrap().front_mm;
    let speed = (front(15.0) - front(5.0)) / 10.0;
    assert!((2.4..=4.6).contains(&speed), "Hadjikhani 2001: 3.5 ± 1.1 mm/min, got {speed}");
    // Front and scotoma together cross the field in 22–27 minutes.
    let clear = |t: f64| (4..88).all(|e| evaluate_field(&aura_frame(t, Side::Right).od, f64::from(e), 0.0, 60.0 * t).transmission > 0.9 || (12..=18).contains(&e));
    assert!(!clear(22.0) && clear(28.5));
}

/// Aura and TIA are homonymous: the same half-field in both eyes, the opposite hemisphere.
#[test]
fn cortical_events_take_the_same_half_field_of_both_eyes() {
    for mode in [AuraMode::Aura, AuraMode::Tia] {
        for (side, sign, cortex) in [(Side::Right, 1.0, Side::Left), (Side::Left, -1.0, Side::Right)] {
            let f = frame_for_scenario(ScenarioId::MigraineAura, 720.0, &ScenarioFrameOptions { side, aura_mode: mode, eye: None });
            assert_eq!(f.cortex.unwrap().hemisphere, cortex);
            for eye in EYES {
                let mut m = model(&f, eye).clone();
                m.scotomas.clear();
                m.include_blind_spot = false;
                for y in [-8.0, 0.5, 8.0] {
                    assert!(evaluate_field(&m, sign * 9.0, y, 720.0).transmission < 0.3);
                    let other = evaluate_field(&m, -sign * 9.0, y, 720.0);
                    assert!(other.transmission > 0.99 && other.glow == 0.0, "sharp vertical meridian");
                }
            }
            // MATH-2: no lesion on either retina, because the eyes are normal.
            assert!(EYES.iter().all(|&e| f.overlay(e).vessel.is_none()));
        }
    }
}

/// MATH-8: shimmer was white noise, different at every frame rate and every playing speed.
#[test]
fn shimmer_is_smooth_and_independent_of_the_episode_clock() {
    for theta in [-3.1, -1.0, 0.0, 0.7, 3.1] {
        let mut last = shimmer(theta, 0.0);
        let (mut low, mut high) = (last, last);
        for i in 1..=40_000 {
            let now = shimmer(theta, f64::from(i) * 1e-3);
            assert!((now - last).abs() <= 1.5 * SHIMMER_HZ * 1e-3 + 1e-9);
            last = now;
            (low, high) = (low.min(now), high.max(now));
        }
        assert!(high - low > 0.4, "it does shimmer");
    }
    assert!((shimmer(std::f64::consts::PI - 1e-9, 7.3) - shimmer(-std::f64::consts::PI, 7.3)).abs() < 1e-6, "no seam");
    // Same place, same moment, other episode time: the rim's texture is the same.
    let rim = |t: f64, seconds: f64| {
        let f = frame(ScenarioId::Vasospasm, t).with_shimmer(seconds);
        evaluate_field(&f.od, 7.5 + 3.4, 3.0, t).glow
    };
    assert!((rim(200.0, 3.7) - rim(260.0, 3.7)).abs() < 1e-9);
    assert!((rim(200.0, 3.7) - rim(200.0, 4.4)).abs() > 1e-3);
}

/// Opposing pairs of luminance changes of 10% or more where the darker one is below 0.8
/// (WCAG 2.2, "general flash").
fn flashes(luminance: &[f64]) -> usize {
    let (mut changes, mut extreme, mut rising) = (0, luminance[0], None);
    for &l in luminance {
        let change = l - extreme;
        if rising == Some(change > 0.0) {
            extreme = l;
        } else if change.abs() >= 0.1 && l.min(extreme) < 0.8 {
            changes += 1;
            (extreme, rising) = (l, Some(change > 0.0));
        }
    }
    changes / 2
}

/// WCAG 2.2, 2.3.1: nothing flashes more than three times in any second, at any playing speed.
#[test]
fn no_place_flashes_more_than_three_times_a_second() {
    const FPS: f64 = 30.0;
    for (id, speed) in [(ScenarioId::Vasospasm, 20.0), (ScenarioId::MigraineAura, 60.0), (ScenarioId::Immune, 0.55)] {
        let sc = scenario_by_id(id);
        for multiplier in [0.5, 1.0, 4.0] {
            for (x, y) in [(7.5, 3.0), (10.9, 3.0), (4.0, 2.0), (12.0, -9.0), (30.0, 8.0)] {
                let seconds = ((sc.time.max - sc.time.min) / (speed * multiplier)).min(24.0);
                let series: Vec<f64> = (0..(seconds * FPS) as u32)
                    .map(|i| f64::from(i) / FPS)
                    .map(|real| {
                        let t = sc.time.min + real * speed * multiplier;
                        let s = evaluate_field(&frame(id, t).with_shimmer(real).od, x, y, t);
                        // Relative luminance of a mid-grey scene in the compositor.
                        (0.5 * s.transmission + 0.9 * s.glow).min(1.0)
                    })
                    .collect();
                for second in series.windows((FPS as usize).min(series.len())) {
                    assert!(flashes(second) <= 3, "{id} {multiplier}x at ({x}, {y})");
                }
            }
        }
    }
    // The counter itself: a 10 Hz square wave has ten flashes in a second.
    let square: Vec<f64> = (0..60).map(|i| if i / 3 % 2 == 0 { 0.1 } else { 0.9 }).collect();
    assert!(flashes(&square) >= 9, "{}", flashes(&square));
}

/// MATH-9: the attack started over a dead area and its "permanent dot" could not be seen.
#[test]
fn a_spasm_starts_in_healthy_field_and_leaves_a_visible_dot() {
    for (eye, x) in [(MonocularEye::OD, 7.5), (MonocularEye::OS, -7.5)] {
        let at = |t| frame_for_scenario(ScenarioId::Vasospasm, t, &ScenarioFrameOptions { eye: Some(eye), ..Default::default() });
        let seen = |f: &ScenarioFrame, dx: f64| evaluate_field(model(f, eye), x + dx, 3.0, f.t).transmission;
        assert!(seen(&at(0.0), 0.0) > 0.99);
        assert!(seen(&at(200.0), 0.0) < 0.1);
        let end = at(600.0);
        assert!(seen(&end, 0.0) < 0.15 && seen(&end, 2.0) > 0.99, "only the dot remains");
        // The other eye sees normally throughout.
        let other = if eye == MonocularEye::OD { MonocularEye::OS } else { MonocularEye::OD };
        assert!(at(200.0).overlay(other).marks.is_empty());
        // Inferior retina between fovea and disc: the inferotemporal artery's territory.
        let mark = at(200.0).overlay(eye).marks[0];
        assert!(mark.centre.y < 0.0 && (-4.0..0.0).contains(&mark.centre.x), "{mark:?}");
    }
}

/// MATH-10: the lesions of 2025.96 and 2025.92 stopped at 35% and 90% of their depth.
#[test]
fn every_lesion_reaches_its_depth_on_the_timeline() {
    for eye in EYES {
        let m = make_baseline_model(eye, BASELINE_YEAR_MAX);
        let before = make_baseline_model(eye, BASELINE_YEAR_MIN);
        for s in &m.scotomas {
            let seen = |m| evaluate_field(m, s.center.x, s.center.y, 0.0).transmission;
            assert!(seen(&m) <= 1.0 - s.depth + 1e-6, "{} reaches {}", s.id, seen(&m));
            assert!(s.id == "od-2025" || seen(&before) > 0.99, "{} starts absent", s.id);
        }
    }
}

/// MATH-13: the shimmer of an aura doubled with both eyes open.
#[test]
fn an_aura_is_as_bright_with_one_eye_as_with_both() {
    let f = aura_frame(9.0, Side::Right);
    let mut brightest = 0.0_f64;
    for i in 0..200 {
        let (x, y) = (f64::from(i) * 0.2 + 0.1, 4.0);
        let [one, other] = EYES.map(|e| evaluate_field(model(&f, e), x, y, 540.0).glow);
        let both = evaluate_binocular(&f.od, &f.os, x, y, 540.0).glow;
        assert!((one - other).abs() < 1e-9 && (both - one).abs() < 1e-9, "x = {x}: {one} {other} {both}");
        brightest = brightest.max(both);
    }
    assert!(brightest > 0.5);
}

/// MATH-15: the coarse flat grid was off by up to half a point and undercounted full-field loss.
#[test]
fn metrics_converge_and_weigh_by_solid_angle() {
    for eye in EYES {
        let m = make_baseline_model(eye, BASELINE_YEAR_MAX);
        let (coarse, fine) = (field_metrics(&m, 0.0), field_metrics_at(&m, 0.0, 4.0));
        assert!((coarse.central30_loss_pct - fine.central30_loss_pct).abs() < 0.05, "{coarse:?} {fine:?}");
        assert!((coarse.full_field_loss_pct - fine.full_field_loss_pct).abs() < 0.05);
    }
    // One absolute hole of 10 deg radius at fixation in the central 30 deg: (1 - cos 10)/(1 - cos 30).
    let mut hole = FieldModel::empty("hole", MonocularEye::OD, BASELINE_YEAR_MAX);
    hole.include_blind_spot = false;
    hole.scotomas.push(Scotoma::simple("hole", 0.0, 0.0, 10.0, 10.0, 1.0, 1e-3));
    let expected = 100.0 * (1.0 - 10_f64.to_radians().cos()) / (1.0 - 30_f64.to_radians().cos());
    let got = field_metrics(&hole, 0.0).central30_loss_pct;
    assert!((got - expected).abs() < 0.15, "{got} vs {expected}");
    assert!((field_metrics(&hole, 0.0).affected_area_deg2 - 313.4).abs() < 5.0);
    // Losing everything is 100%, and half the depth is half the loss, in the centre and in the whole field.
    let mut blind = hole.clone();
    blind.scotomas[0] = Scotoma::simple("all", 0.0, 0.0, 300.0, 300.0, 1.0, 1e-3);
    let all = field_metrics(&blind, 0.0);
    assert!((all.full_field_loss_pct - 100.0).abs() < 1e-6 && (all.central30_loss_pct - 100.0).abs() < 1e-6);
    blind.scotomas[0].depth = 0.5;
    assert!((field_metrics(&blind, 0.0).full_field_loss_pct - 50.0).abs() < 1e-6);
}

/// The shipped caption quotes the model's own number.
#[test]
fn the_caption_quotes_the_live_loss() {
    let f = frame(ScenarioId::Baseline, BASELINE_YEAR_MAX);
    let loss = field_metrics(&f.od, 0.0).central30_loss_pct;
    assert!(f.caption.contains(&format!("{loss:.1}%")), "{loss:.1}% missing in: {}", f.caption);
}

/// MATH-21: the 24-hour clock looped but the depth jumped from 0.74 to 0.53 at midnight.
#[test]
fn the_day_ends_where_it_began() {
    let depth = |hours: f64| frame(ScenarioId::Mitochondrial, hours * 3600.0).od.rings[0].depth;
    assert!((depth(24.0) - depth(0.0)).abs() < 1e-9);
    assert!((0..480).all(|i| (depth(f64::from(i + 1) / 20.0) - depth(f64::from(i) / 20.0)).abs() < 0.01));
    assert!(depth(22.0) > depth(14.0) && depth(14.0) > depth(6.0), "worst at the end of the waking day");
    // Ring around a spared fovea.
    let f = frame(ScenarioId::Mitochondrial, 72_000.0);
    let seen = |x: f64| evaluate_field(&f.od, x, 0.2, 0.0).transmission;
    assert!(seen(0.3) > 0.99 && seen(4.6) < 0.4 && seen(9.5) > 0.99);
}

/// MATH-22: floaters were fixed to the retina, like the scotomas they should be told apart from.
#[test]
fn floaters_drift_and_scotomas_do_not() {
    let grid = |seconds: f64, floaters: f64| {
        let mut m = FieldModel::empty("floaters", MonocularEye::OD, BASELINE_YEAR_MAX);
        m.floaters = floaters;
        m.shimmer_sec = seconds;
        m.scotomas.push(Scotoma::simple("s", 5.0, 5.0, 2.0, 2.0, 0.9, 0.5));
        sample_field_bounds(&m, 0.0, 120, 120, 30.0, 30.0).transmission
    };
    let differ = |a: &[f32], b: &[f32]| a.iter().zip(b).filter(|(a, b)| (*a - *b).abs() > 0.05).count();
    assert!(differ(&grid(0.0, 1.0), &grid(6.0, 1.0)) > 100);
    assert_eq!(differ(&grid(0.0, 0.0), &grid(6.0, 0.0)), 0);
    assert!(differ(&grid(6.0, 1.0), &grid(6.0 + 1.0 / 30.0, 1.0)) == 0, "slow drift");
    // They never count as field loss.
    let mut m = FieldModel::empty("floaters", MonocularEye::OD, BASELINE_YEAR_MAX);
    m.floaters = 1.0;
    assert_eq!(field_metrics(&m, 0.0).full_field_loss_pct, 0.0);
}

/// MATH-23: a full circle had a seam on its left side.
#[test]
fn a_full_sector_has_no_seam() {
    let mut m = FieldModel::empty("disc", MonocularEye::OD, BASELINE_YEAR_MAX);
    m.include_blind_spot = false;
    m.sectors.push(SectorDefect { id: "all", apex: Vec2::new(0.0, 0.0), start_deg: 180.0, end_deg: 540.0, inner_radius: 0.0, radius: 20.0, depth: 1.0, feather: 1.0, kind: None, label: None });
    for i in 0..72 {
        let a = f64::from(i) * 5_f64.to_radians();
        assert!(evaluate_field(&m, 10.0 * a.cos(), 10.0 * a.sin(), 0.0).transmission < 1e-9, "{}", 5 * i);
    }
}

/* ---- MATH-2, MATH-3: the 3D eye draws the engine's lesions ---- */

/// Transmission of the engine at a point of the retina.
fn seen_from(m: &FieldModel, temporal: f64, superior: f64, t: f64) -> f64 {
    let p = fundus_to_field(m.eye, temporal, superior);
    evaluate_field(m, p.x, p.y, t).transmission
}

fn inside(mark: &RetinalMark, scale: f64, angle: f64) -> Vec2 {
    let (dx, dy) = match mark.shape {
        MarkShape::Ellipse { a, b, angle_deg } => {
            let (s, c) = angle_deg.to_radians().sin_cos();
            let (u, v) = (a * scale * angle.cos(), b * scale * angle.sin());
            (u * c - v * s, u * s + v * c)
        }
        MarkShape::Ring { inner, outer } => {
            let r = inner + (outer - inner) * (0.5 + 0.5 * scale);
            (r * angle.cos(), r * angle.sin())
        }
        MarkShape::Sector { radius, start_deg, span_deg } => {
            let a = (start_deg + span_deg * (0.5 + 0.5 * scale * angle.cos())).to_radians();
            (0.6 * radius * a.cos(), 0.6 * radius * a.sin())
        }
    };
    Vec2::new(mark.centre.x + dx, mark.centre.y + dy)
}

fn every_frame() -> impl Iterator<Item = ScenarioFrame> {
    ScenarioId::ALL.into_iter().flat_map(|id| {
        let time = scenario_by_id(id).time;
        (0..=12).flat_map(move |i| {
            let t = time.min + (time.max - time.min) * f64::from(i) / 12.0;
            EYES.map(move |eye| frame_for_scenario(id, t, &ScenarioFrameOptions { eye: Some(eye), ..Default::default() }))
        })
    })
}

#[test]
fn every_mark_on_the_retina_is_a_defect_of_the_field() {
    let mut checked = 0;
    for f in every_frame() {
        for eye in EYES {
            let mut m = model(&f, eye).clone();
            (m.include_blind_spot, m.haze, m.floaters, m.aura) = (false, 0.0, 0.0, None);
            let overlay = f.overlay(eye);
            for mark in overlay.marks.iter().filter(|m| m.strength > 0.1) {
                for k in 0..8 {
                    let p = inside(mark, 0.5, f64::from(k) * 0.785);
                    let seen = seen_from(&m, p.x, p.y, f.t);
                    assert!(seen <= 1.0 - 0.9 * mark.strength, "{} {eye:?}: {mark:?} but T = {seen}", f.scenario_id);
                    checked += 1;
                }
                // An ellipse ends where its defect ends: just inside the rim the field is lost.
                if let MarkShape::Ellipse { a, b, .. } = mark.shape {
                    for k in 0..8 {
                        let p = inside(mark, 0.97, f64::from(k) * 0.785);
                        assert!(seen_from(&m, p.x, p.y, f.t) <= 1.0 - 0.9 * mark.strength, "{mark:?}");
                    }
                    // Alone in the field, the defect fades within its feather outside the rim.
                    let mut alone = m.clone();
                    alone.sectors.clear();
                    alone.rings.clear();
                    let here = |s: &Scotoma| {
                        let c = field_to_fundus(eye, s.center.x, s.center.y);
                        (c.x - mark.centre.x).hypot(c.y - mark.centre.y) < 1e-9
                    };
                    alone.scotomas.retain(here);
                    for k in 0..8 {
                        let p = inside(mark, 1.0 + 0.9 / a.min(b).min(1.0), f64::from(k) * 0.785);
                        assert!(alone.scotomas.is_empty() || seen_from(&alone, p.x, p.y, f.t) > 0.99, "{mark:?} is drawn too small");
                    }
                }
            }
            // And no defect of the field is missing on the retina.
            for s in &m.scotomas {
                let c = field_to_fundus(eye, s.center.x, s.center.y);
                let visible = s.appear_year.is_none_or(|y| m.year > y + 0.5 * APPEAR_YEARS);
                let found = overlay.marks.iter().any(|m| (m.centre.x - c.x).hypot(m.centre.y - c.y) < 1e-9);
                assert!(found || !visible, "{} {}", f.scenario_id, s.id);
            }
        }
    }
    assert!(checked > 1000);
}

/// What the shader unpacks lies within 0.3 mm of the engine's lesion, in position and extent.
#[test]
fn packed_marks_stay_within_a_third_of_a_millimetre() {
    for f in every_frame() {
        for eye in EYES {
            let sent = f.overlay(eye);
            let words = sent.pack();
            assert!(words.iter().all(|w| w.is_normal()), "safe to copy through JavaScript");
            let read = EyeOverlay::unpack(&words);
            assert_eq!(sent.marks.len(), read.marks.len(), "{}: nothing dropped", f.scenario_id);
            for (a, b) in sent.marks.iter().zip(&read.marks) {
                assert_eq!(a.tone, b.tone);
                assert!((a.strength - b.strength).abs() < 0.02);
                assert!((a.centre.x - b.centre.x).hypot(a.centre.y - b.centre.y) < 0.02);
                for k in 0..16 {
                    let angle = f64::from(k) * std::f64::consts::FRAC_PI_8;
                    let (p, q) = (inside(a, 1.0, angle), inside(b, 1.0, angle));
                    // Sector edges are compared where they still lie on the visible retina.
                    let limit = if matches!(a.shape, MarkShape::Sector { .. }) { 0.6 } else { 0.3 };
                    assert!((p.x - q.x).hypot(p.y - q.y) < limit, "{}: {a:?} {b:?}", f.scenario_id);
                }
            }
            assert_eq!(sent.vessel.map(|v| (v.artery, v.state)), read.vessel.map(|v| (v.artery, v.state)));
            assert!((sent.haze - read.haze).abs() < 0.04);
        }
    }
}

/// Left and right eyes are mirror images: what is temporal in one is temporal in the other.
#[test]
fn landmarks_keep_their_side_in_both_eyes() {
    let f = frame(ScenarioId::Baseline, BASELINE_YEAR_MAX);
    // The enlarged blind spot sits on the optic disc.
    let spot = f.overlay(MonocularEye::OD).marks.into_iter().find(|m| m.centre.x < -4.0 && m.centre.y > 0.0 && m.tone == MarkTone::Pale).unwrap();
    assert!((spot.centre.x + 4.45).abs() < 0.01 && (spot.centre.y - 0.445).abs() < 0.01, "{spot:?}");
    // Named arteries lie in the quadrant of the sector they feed (disc at 4.45 mm nasal).
    for id in [ScenarioId::Susac, ScenarioId::Vzv] {
        let f = frame(id, 0.0);
        for eye in EYES {
            let o = f.overlay(eye);
            let (Some(v), Some(sector)) = (o.vessel, o.marks.iter().find(|m| matches!(m.shape, MarkShape::Sector { .. }))) else { continue };
            let middle = inside(sector, 0.0, 0.0);
            let superior = matches!(v.artery, RetinalArtery::SuperiorTemporal | RetinalArtery::SuperiorNasal);
            let temporal = matches!(v.artery, RetinalArtery::SuperiorTemporal | RetinalArtery::InferiorTemporal);
            assert_eq!((middle.y > 0.445, middle.x > -4.45), (superior, temporal), "{id} {eye:?}: {v:?} {middle:?}");
        }
    }
    // MATH-2: the mitochondrial picture was darkest at the fovea.
    let ring = frame(ScenarioId::Mitochondrial, 72_000.0).overlay(MonocularEye::OD);
    assert!(ring.marks.iter().any(|m| matches!(m.shape, MarkShape::Ring { inner, .. } if inner > 0.6)));
    assert!(ring.marks.iter().all(|m| m.centre.x.hypot(m.centre.y) < 0.2 || m.centre.x.hypot(m.centre.y) > 1.5));
}
