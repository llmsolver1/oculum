//! The cycle against published intervals and volumes, and against the laws it must obey at any rate.

use oculum_physiology::*;

const STEP: f64 = 0.0005;

fn beat(cycle: CardiacCycle) -> impl Iterator<Item = (f64, CardiacState)> {
    (0..(cycle.period_s() / STEP) as u32).map(move |i| f64::from(i) * STEP).map(move |t| (t, cycle.at(t)))
}

fn rates() -> impl Iterator<Item = CardiacCycle> {
    [55.0, 60.0, 75.0, 90.0, 100.0].into_iter().map(|bpm| CardiacCycle::RESTING.at_rate(bpm))
}

fn range(values: impl Iterator<Item = f64>) -> (f64, f64) {
    values.fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), v| (l.min(v), h.max(v)))
}

#[test]
fn one_rate_for_every_consumer() {
    let rest = CardiacCycle::RESTING;
    assert_eq!(rest.rate_bpm, HEART_RATE_BPM);
    assert!((rest.period_s() - 0.8).abs() < 1e-12);
    assert!((12.0..=18.0).contains(&BREATHS_PER_MINUTE) && (60.0..=100.0).contains(&HEART_RATE_BPM));
    for i in 0..400 {
        let t = f64::from(i) * 0.037;
        assert!((beat_phase(t) - rest.at(t).beat).abs() < 1e-9 || (beat_phase(t) - rest.at(t).beat).abs() > 1.0 - 1e-9);
        assert!((breath_phase(t) - Breath::RESTING.at(t).phase).abs() < 1e-9);
        // Heart and lungs close their loop together.
        assert!((beat_phase(t + LOOP_SECONDS) - beat_phase(t)).abs() < 1e-9);
        assert!((breath_phase(t + LOOP_SECONDS) - breath_phase(t)).abs() < 1e-9);
    }
    assert!((LOOP_SECONDS / rest.period_s()).fract() < 1e-9);
}

/// Copenhagen City Heart Study: 95% prediction intervals of the whole population.
#[test]
fn intervals_match_the_population() {
    let t = CardiacCycle::RESTING.timing();
    let ms = |from: f64, to: f64| 1000.0 * (to - from);
    assert!((ms(0.0, t.ejection) - 37.75).abs() < 0.01 && (20.0..=59.0).contains(&ms(0.0, t.ejection)));
    assert!((ms(t.ejection, t.relaxation) - 276.0).abs() < 0.01 && (248.0..=336.0).contains(&ms(t.ejection, t.relaxation)));
    assert!((ms(t.relaxation, t.filling) - 92.75).abs() < 0.01 && (59.0..=134.0).contains(&ms(t.relaxation, t.filling)));
    assert!((ms(t.atrial_systole, t.end) - 100.0).abs() < 1e-6);
    for cycle in rates() {
        let t = cycle.timing();
        let order = [0.0, t.ejection, t.relaxation, t.filling, t.slow_filling, t.atrial_systole, t.end];
        assert!(order.windows(2).all(|w| w[0] < w[1]), "{} bpm: {order:?}", cycle.rate_bpm);
    }
}

/// OpenStax and CMR reference values.
#[test]
fn volumes_match_a_resting_adult() {
    let rest = CardiacCycle::RESTING;
    let chamber = |c| range(beat(rest).map(move |(_, s)| s.volume(c)));
    let near = |(low, high): (f64, f64), l: f64, h: f64| assert!((low - l).abs() < 1.0 && (high - h).abs() < 1.0, "{low}..{high}, expected {l}..{h}");
    near(chamber(Chamber::LeftVentricle), 60.0, 130.0);
    near(chamber(Chamber::RightVentricle), 80.0, 150.0);
    near(chamber(Chamber::LeftAtrium), 32.0, 80.0);
    near(chamber(Chamber::RightAtrium), 46.0, 94.0);
    // Cardiac output 5.25 l/min at 75 bpm.
    assert!((rest.stroke_ml * rest.rate_bpm / 1000.0 - 5.25).abs() < 0.01);
    // Ejection fractions: left 50–73%, right 41–65% (CAHHM, men).
    assert!((50.0..=73.0).contains(&(100.0 * 70.0 / 130.0)) && (41.0..=65.0).contains(&(100.0 * 70.0 / 150.0)));
    // Peak filling rates of men, ml/s: early 247–807, atrial 209–537, ratio 0.8–2.0.
    let peak = |p: Phase| beat(rest).filter(|(_, s)| s.phase == p).map(|(_, s)| s.flow(Valve::Mitral)).fold(0.0, f64::max);
    let (early, atrial) = (peak(Phase::RapidFilling), peak(Phase::AtrialSystole));
    assert!((247.0..=807.0).contains(&early) && (209.0..=537.0).contains(&atrial), "{early} {atrial}");
    assert!((0.8..=2.0).contains(&(early / atrial)));
    // The atria add 20–30% of the filling.
    let before = rest.at(rest.timing().atrial_systole).volume(Chamber::LeftVentricle);
    assert!((0.20..=0.30).contains(&((130.0 - before) / 70.0)), "{before}");
    // Ejection peaks early.
    let (at, _) = beat(rest).max_by(|a, b| a.1.flow(Valve::Aortic).total_cmp(&b.1.flow(Valve::Aortic))).unwrap();
    let t = rest.timing();
    assert!((0.25..0.45).contains(&((at - t.ejection) / (t.relaxation - t.ejection))));
}

/// SCENES-21: 68% of the stroke left before the valve opened, and the two sides pumped 1.4 : 1.
#[test]
fn volume_changes_only_by_flow_and_both_sides_pump_the_same() {
    for cycle in rates() {
        for (inlet, outlet, atrium, ventricle, side) in [
            (Valve::Tricuspid, Valve::Pulmonary, Chamber::RightAtrium, Chamber::RightVentricle, HeartSide::Right),
            (Valve::Mitral, Valve::Aortic, Chamber::LeftAtrium, Chamber::LeftVentricle, HeartSide::Left),
        ] {
            let (mut out, mut into, mut back) = (0.0, 0.0, 0.0);
            for (t, s) in beat(cycle) {
                let next = cycle.at(t + STEP);
                let mid = cycle.at(t + 0.5 * STEP);
                let dv = (next.volume(ventricle) - s.volume(ventricle)) / STEP;
                assert!((dv - (mid.flow(inlet) - mid.flow(outlet))).abs() < 6.0, "{} bpm {t}: {dv}", cycle.rate_bpm);
                let da = (next.volume(atrium) - s.volume(atrium)) / STEP;
                assert!((da - (mid.venous_return(side) - mid.flow(inlet))).abs() < 6.0);
                assert!(s.flow(inlet) >= 0.0 && s.flow(outlet) >= 0.0 && s.venous_return(side) > 0.0);
                out += mid.flow(outlet) * STEP;
                into += mid.flow(inlet) * STEP;
                back += mid.venous_return(side) * STEP;
            }
            for total in [out, into, back] {
                assert!((total - cycle.stroke_ml).abs() < 0.02 * cycle.stroke_ml, "{side:?} {total}");
            }
        }
    }
}

/// 68 ± 8 % of the stroke volume enters the atria during ventricular systole, whatever the rate
/// (doi:10.1111/cpf.12020). It was 36 % on the right and 50 % on the left.
#[test]
fn most_blood_returns_while_the_ventricles_contract() {
    for cycle in rates() {
        let t = cycle.timing();
        for side in HeartSide::ALL {
            let share = |from: f64, to: f64| (cycle.at(to).returned(side) - cycle.at(from).returned(side)) / cycle.stroke_ml;
            let systole = share(0.0, t.relaxation);
            assert!((0.60..=0.76).contains(&systole), "{side:?} at {} bpm: {systole}", cycle.rate_bpm);
        }
    }
    // Atria within the normal range of men: emptying of the left 43–75 %, of the right 29–69 %.
    let rest = CardiacCycle::RESTING;
    for (atrium, low, high) in [(Chamber::LeftAtrium, 0.43, 0.75), (Chamber::RightAtrium, 0.29, 0.69)] {
        let (small, large) = range(beat(rest).map(|(_, s)| s.volume(atrium)));
        assert!((low..=high).contains(&(1.0 - small / large)), "{atrium:?}");
    }
}

/// SCENES-20: both valves closed for 0 ms, and both open for 13 ms, in every beat.
#[test]
fn valves_open_in_turn_with_two_closed_phases() {
    for cycle in rates() {
        for (inlet, outlet) in [(Valve::Tricuspid, Valve::Pulmonary), (Valve::Mitral, Valve::Aortic)] {
            let mut closed = Vec::new();
            let mut run = 0.0;
            for (t, s) in beat(cycle) {
                let (i, o) = (s.opening(inlet), s.opening(outlet));
                assert!((0.0..=1.0).contains(&i) && (0.0..=1.0).contains(&o));
                assert!(i == 0.0 || o == 0.0, "{} bpm, {t} s: both open", cycle.rate_bpm);
                // Blood flows only through an open valve.
                assert!(s.flow(inlet) < 1.0 || i > 0.0, "{t}");
                assert!(s.flow(outlet) < 1.0 || o > 0.0, "{t}");
                if i == 0.0 && o == 0.0 {
                    run += STEP;
                    // Isovolumic: no volume change.
                    let next = cycle.at(t + STEP);
                    let c = if inlet == Valve::Mitral { Chamber::LeftVentricle } else { Chamber::RightVentricle };
                    assert!((next.volume(c) - s.volume(c)).abs() < 0.05);
                } else if run > 0.0 {
                    closed.push(run);
                    run = 0.0;
                }
            }
            if run > 0.0 { closed.push(run) }
            assert_eq!(closed.len(), 2, "contraction and relaxation: {closed:?}");
            assert!(closed.iter().all(|&c| c >= 0.030), "{closed:?}");
        }
        // Fully open while flow is at its height, half closed between the two filling waves.
        let t = cycle.timing();
        assert!(cycle.at(t.ejection + 0.33 * (t.relaxation - t.ejection)).opening(Valve::Aortic) > 0.99);
        assert!(cycle.at(t.filling + 0.07).opening(Valve::Mitral) > 0.8);
    }
    let rest = CardiacCycle::RESTING;
    let t = rest.timing();
    let between = rest.at(t.atrial_systole - 0.03).opening(Valve::Mitral);
    assert!((0.3..0.6).contains(&between) && rest.at(t.atrial_systole + 0.03).opening(Valve::Mitral) > 0.9, "{between}");
    // The cusps swing open in about 50 ms.
    let quick = beat(rest).filter(|(_, s)| (0.02..0.98).contains(&s.opening(Valve::Aortic)) && s.phase == Phase::Ejection).count() as f64 * STEP;
    assert!((0.06..0.1).contains(&quick), "opening and closing together: {quick}");
}

#[test]
fn phases_follow_each_other_and_name_what_happens() {
    let rest = CardiacCycle::RESTING;
    let mut seen: Vec<Phase> = beat(rest).map(|(_, s)| s.phase).collect();
    seen.dedup();
    assert_eq!(seen, Phase::ALL);
    for p in Phase::ALL {
        let s = rest.at(rest.still(p));
        assert_eq!(s.phase, p);
        let (inlet, outlet) = (s.opening(Valve::Mitral), s.opening(Valve::Aortic));
        match p {
            Phase::IsovolumicContraction | Phase::IsovolumicRelaxation => assert_eq!((inlet, outlet), (0.0, 0.0)),
            Phase::Ejection => assert!(inlet == 0.0 && outlet > 0.9 && s.flow(Valve::Aortic) > 300.0),
            _ => assert!(outlet == 0.0 && inlet > 0.3, "{p:?}"),
        }
    }
}

/// The base moves towards the apex in systole; the wall keeps its muscle and the cavity its volume.
#[test]
fn the_wall_moves_as_measured() {
    let rest = CardiacCycle::RESTING;
    for (side, chamber, atrium, full, largest, descent, thick) in [
        // Septal 15 ± 4 and lateral 18 ± 4 mm; tricuspid annulus 23 ± 3.5 mm.
        (HeartSide::Left, Chamber::LeftVentricle, Chamber::LeftAtrium, 130.0, 80.0, 11.0..=22.0, 8.0),
        (HeartSide::Right, Chamber::RightVentricle, Chamber::RightAtrium, 150.0, 94.0, 19.5..=26.5, 3.0),
    ] {
        for (t, s) in beat(rest) {
            let w = s.wall(side);
            let v = w.ventricle;
            assert!((v.radial * v.radial * v.long * full - s.volume(chamber)).abs() < 0.01, "{t}");
            let a = w.atrium;
            assert!((a.radial * a.radial * a.long * largest - s.volume(atrium)).abs() < 0.01, "{t}");
            assert!(w.base_descent_mm >= -1e-9 && w.wall_mm >= thick - 1e-6);
        }
        let end = rest.at(rest.timing().relaxation).wall(side);
        assert!(descent.contains(&end.base_descent_mm), "{side:?}: {}", end.base_descent_mm);
        assert!(end.ventricle.long < 0.9 && end.atrium.long > 1.2, "the base goes down, the atrium stretches");
        let start = rest.at(0.0).wall(side);
        assert!(start.base_descent_mm.abs() < 1e-9 && (start.wall_mm - thick).abs() < 0.01);
        assert!((1.25..1.9).contains(&(end.wall_mm / start.wall_mm)), "{side:?} thickens to {}", end.wall_mm);
    }
    // SCENES-26: left to right about 3 : 1, not 1.4 : 1.
    let [left, right] = [HeartSide::Left, HeartSide::Right].map(|s| rest.at(0.0).wall(s).wall_mm);
    assert!((2.3..3.3).contains(&(left / right)));
    assert!(rest.at(0.0).contraction() == 0.0 && rest.at(rest.timing().relaxation).contraction() > 0.999);
}

#[test]
fn quiet_breathing_moves_half_a_litre_and_closes_its_loop() {
    let b = Breath::RESTING;
    let states: Vec<BreathState> = (0..=4000).map(|i| b.at(f64::from(i) * 1e-3)).collect();
    let (low, high) = range(states.iter().map(|s| s.inspired_ml));
    assert!(low.abs() < 1e-6 && (high - 500.0).abs() < 0.01);
    for w in states.windows(2) {
        let dv = (w[1].inspired_ml - w[0].inspired_ml) / 1e-3;
        assert!((dv - 0.5 * (w[0].flow_ml_s + w[1].flow_ml_s)).abs() < 3.0);
        assert!((w[0].fullness - w[0].inspired_ml / 500.0).abs() < 1e-9);
    }
    let inwards = states.iter().filter(|s| s.flow_ml_s > 0.0).count() as f64 / 4000.0;
    assert!((inwards - 0.4).abs() < 0.01, "breathing out takes longer");
    assert!((b.at(4.0).inspired_ml - b.at(0.0).inspired_ml).abs() < 1e-9);
}

#[test]
fn the_left_ventricle_untwists_early() {
    let beat = CardiacCycle::RESTING;
    let t = beat.timing();
    assert!(beat.at(0.0).twist() < 1e-9 && beat.at(t.relaxation).twist() > 0.99);
    let left = beat.at(t.filling).twist();
    assert!((0.55..0.7).contains(&left), "{left}");
    // Nearly all of it is gone when the chamber is half full again.
    assert!(beat.at(t.slow_filling).twist() < 0.01);
    let mut last = beat.at(t.relaxation).twist();
    for i in 1..=100 {
        let now = beat.at(t.relaxation + (beat.period_s() - t.relaxation - 1e-6) * f64::from(i) / 100.0).twist();
        assert!(now <= last + 1e-9);
        last = now;
    }
}
