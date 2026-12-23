//! Known blocks of the heart. What the leads should show is written from the sources, not from the model.
//!
//! The patterns of normal conduction and of the four bundle blocks were used to set the constants of the
//! activation (see the README). The patterns of closed arteries and scars were not: they are a real check.

use oculum_pathways::heart::{self, Effect, muscle::LEADS, rhythm::Kind};
use oculum_pathways::why::source_by_key;
use oculum_pathways::State;

fn run(text: &str) -> Effect {
    heart::effect(&State::parse(text).unwrap_or_else(|| panic!("{text}")))
}

/// Smallest change that counts, mV.
const UP: f64 = 0.05;

struct Block {
    state: &'static str,
    up: &'static [&'static str],
    down: &'static [&'static str],
    /// Leads that must not rise, or not sink.
    not_up: &'static [&'static str],
    not_down: &'static [&'static str],
    sources: &'static [&'static str],
}

const INFERIOR: &[&str] = &["II", "III", "aVF"];

const BLOCKS: [Block; 18] = [
    Block { state: "heart.lad-prox_x", up: &["V1", "V2", "V3", "V4", "aVR"], down: INFERIOR, not_up: &["V6"], not_down: &["aVL"], sources: &["engelen", "zimetbaum"] },
    // Beyond the first septal and diagonal branches the lower leads do not sink.
    Block { state: "heart.lad-mid_x", up: &["V2", "V3", "V4"], down: &[], not_up: &["aVL"], not_down: INFERIOR, sources: &["engelen", "zimetbaum"] },
    Block { state: "heart.lad-dist_x", up: &["V2", "V3", "V4", "II"], down: &[], not_up: &["aVL"], not_down: INFERIOR, sources: &["sapin", "engelen"] },
    Block { state: "heart.d1_x", up: &["aVL", "V2"], down: &["III", "aVF"], not_up: &["V4", "V5"], not_down: &["I"], sources: &["birnbaum"] },
    Block { state: "heart.s1_x", up: &["V1", "aVR"], down: &["V5"], not_up: &["V5", "V6"], not_down: &["V2"], sources: &["engelen"] },
    Block { state: "heart.lm_n95", up: &["aVR"], down: &["I", "II", "V4", "V5", "V6"], not_up: &["V1"], not_down: &[], sources: &["yamaji", "li"] },
    Block { state: "heart.lm_x", up: &["aVR"], down: INFERIOR, not_up: &[], not_down: &[], sources: &["yamaji"] },
    Block { state: "heart.lcx-prox_x", up: &["aVL", "V5", "V6"], down: &["V1", "V2"], not_up: &["V1", "V2", "V3"], not_down: &["I"], sources: &["zimetbaum", "brady"] },
    Block { state: "heart.om1_x", up: &["aVL"], down: &["V2"], not_up: &["V1", "V2", "V3"], not_down: &["I", "V6"], sources: &["birnbaum"] },
    Block { state: "heart.lcx-dist_x", up: &["V6"], down: &["V1", "V2"], not_up: &["V1", "V2", "V3"], not_down: &["V5"], sources: &["brady", "zimetbaum"] },
    Block { state: "heart.pl_x", up: &[], down: &["V1", "V2"], not_up: &["V1", "V2", "V3"], not_down: &["V6"], sources: &["brady"] },
    Block { state: "heart.rca-prox_x", up: INFERIOR, down: &["I", "aVL"], not_up: &["V5"], not_down: &["V1"], sources: &["zimetbaum", "zhou", "kosuge"] },
    Block { state: "heart.rca-dist_x", up: INFERIOR, down: &["I", "aVL", "V3"], not_up: &["V1"], not_down: &[], sources: &["zimetbaum", "zhou", "kosuge"] },
    Block { state: "heart.pda_x", up: INFERIOR, down: &["aVL"], not_up: &["V2"], not_down: &[], sources: &["zimetbaum"] },
    Block { state: "heart.rv-marginal_x", up: &["V1"], down: &[], not_up: &["V5", "V6"], not_down: &["V1"], sources: &["zimetbaum"] },
    Block { state: "heart.left-dominant.lcx-prox_x", up: INFERIOR, down: &["V1", "V2", "V3"], not_up: &["V1", "V2", "V3"], not_down: &["V6"], sources: &["ortiz-perez", "kosuge", "zimetbaum"] },
    // Too little blood during effort: the same leads sink whichever artery is narrow.
    Block { state: "heart.effort.lad-prox_n75", up: &["aVR"], down: &["V5"], not_up: &["V4", "V5", "V6", "II"], not_down: &["aVR"], sources: &["dunn", "li"] },
    Block { state: "heart.effort.rca-prox_n75", up: &["aVR"], down: &["V5"], not_up: &["V4", "V5", "V6", "II"], not_down: &["aVR"], sources: &["dunn", "li"] },
];

/// Where the model does not give what the source says. Each is explained in the README. The test fails
/// if one of them starts to agree, so that the list stays true.
const DEVIATIONS: [(&str, &str); 5] = [
    // Front and side wall together point down and to the front; the pull to aVR is too weak.
    ("heart.lm_x", "aVR"),
    // The model shows the diagonal block too far to the side: V4 and V5 rise, V2 does not.
    ("heart.d1_x", "V2"),
    ("heart.d1_x", "V4"),
    ("heart.d1_x", "V5"),
    // Sinks, but by less than 0.05 mV.
    ("heart.lm_n95", "I"),
];

#[test]
fn st_segments_match_the_sources() {
    let (mut wrong, mut agree) = (Vec::new(), Vec::new());
    for b in &BLOCKS {
        assert!(b.sources.iter().all(|s| source_by_key(s).is_some()), "{}", b.state);
        let e = run(b.state);
        let mut check = |leads: &[&'static str], ok: fn(f64) -> bool, what: &str| {
            for lead in leads {
                let v = e.st(lead);
                let listed = DEVIATIONS.contains(&(b.state, lead));
                if !ok(v) && !listed {
                    wrong.push(format!("{} {lead}: {v:+.3}, expected {what}", b.state));
                }
                if ok(v) && listed {
                    agree.push(format!("{} {lead}", b.state));
                }
            }
        };
        check(b.up, |v| v >= UP, "up");
        check(b.down, |v| v <= -UP, "down");
        check(b.not_up, |v| v < UP, "not up");
        check(b.not_down, |v| v > -UP, "not down");
    }
    assert!(wrong.is_empty() && agree.is_empty(), "{} leads differ:\n{}\nlisted but right: {agree:?}", wrong.len(), wrong.join("\n"));
}

/// Relations between leads that tell arteries apart.
#[test]
fn relations_between_leads_match_the_sources() {
    let right = run("heart.rca-dist_x");
    assert!(right.st("III") > right.st("II"), "right artery: III above II (zhou)");
    assert!(right.st("aVL") < right.st("I"), "right artery: aVL below I (zhou)");
    let left = run("heart.left-dominant.lcx-prox_x");
    assert!(left.st("II") >= left.st("III"), "circumflex: II not below III (zhou)");
    // ST in V3 against III: small when the right ventricle is hit too, largest for the circumflex.
    let ratio = |e: &Effect| -e.st("V3") / e.st("III");
    let near = run("heart.rca-prox_x");
    assert!(ratio(&near) < ratio(&right) && ratio(&right) < ratio(&left), "kosuge: {:.2} {:.2} {:.2}", ratio(&near), ratio(&right), ratio(&left));
    // Listed deviation: he found more than 1.2 for the circumflex. If the model gets there, change the README.
    assert!((1.0..1.2).contains(&ratio(&left)), "kosuge: {:.2}", ratio(&left));
    // Main stem: aVR not below V1.
    let stem = run("heart.lm_n95");
    assert!(stem.st("aVR") >= stem.st("V1"), "yamaji");
}

#[test]
fn normal_heart_lies_in_the_published_ranges() {
    let e = run("heart");
    let n = &e.numbers;
    // 2nd to 98th percentile of 46,129 people (mason).
    assert!((48.0..=98.0).contains(&n.rate_bpm));
    assert!((113.0..=212.0).contains(&n.pr_ms.unwrap()), "PR {:?}", n.pr_ms);
    assert!((69.0..=109.0).contains(&n.qrs_ms), "QRS {}", n.qrs_ms);
    assert!((325.0..=452.0).contains(&n.qt_ms), "QT {}", n.qt_ms);
    assert!((-30.0..=90.0).contains(&n.axis_deg), "axis {} (surawicz)", n.axis_deg);
    assert!(n.st_mv.iter().all(|v| v.abs() < 0.03), "ST {:?}", n.st_mv);
    // R grows from V1 to V4, S is larger than R in V1 and smaller in V5 and V6.
    let s = |l: &str| e.shape(l);
    assert!(s("V1").r < s("V2").r && s("V2").r < s("V3").r && s("V3").r < s("V4").r, "R {:?}", ["V1", "V2", "V3", "V4"].map(|l| s(l).r));
    assert!(s("V1").r < s("V1").s && s("V5").r > s("V5").s && s("V6").r > s("V6").s);
    // T goes with R; aVR is the mirror image.
    for lead in ["I", "II", "V3", "V4", "V5", "V6"] {
        assert!(n.t_mv[LEADS.iter().position(|l| *l == lead).unwrap()] > 0.05, "T in {lead}: {:?}", n.t_mv);
    }
    assert!(n.t_mv[3] < 0.0);
    // First active: septum on the left. Last: base (durrer).
    let last = (1..=20).max_by(|&a, &b| e.segment_ms[a].total_cmp(&e.segment_ms[b])).unwrap();
    assert!([4, 5, 6, 18].contains(&last), "last segment {last}: {:?}", e.segment_ms);
}

/// Criteria of the AHA/ACCF/HRS statement (surawicz).
#[test]
fn bundle_blocks_meet_the_criteria() {
    let e = run("heart.rbb_x");
    assert!(e.numbers.qrs_ms >= 120.0, "right bundle: QRS {}", e.numbers.qrs_ms);
    let v1 = e.shape("V1");
    assert!(v1.r > 0.0 && v1.s > 0.0 && v1.r2 > v1.r, "right bundle: rSR' in V1 {v1:?}");
    assert!(e.shape("I").s > 0.1 && e.shape("V6").s > 0.1, "right bundle: S in I and V6");

    let e = run("heart.lbb_x");
    assert!(e.numbers.qrs_ms >= 120.0, "left bundle: QRS {}", e.numbers.qrs_ms);
    for lead in ["I", "V5", "V6"] {
        let s = e.shape(lead);
        assert!(s.q == 0.0 && s.r > s.s, "left bundle: no q, large R in {lead}: {s:?}");
    }
    let v1 = e.shape("V1");
    assert!(v1.s.max(v1.q) > 3.0 * v1.r, "left bundle: rS or QS in V1: {v1:?}");
    // T against QRS.
    assert!(e.numbers.t_mv[11] < 0.0 && e.numbers.t_mv[6] > 0.0, "left bundle: T {:?}", e.numbers.t_mv);
    // Measured: 44 ms after the start in hearts without other disease (vassallo). The model is faster: README.
    let first_left = heart::muscle::Muscle::get().nodes.iter().zip(&e.ventricles.active_ms).filter(|n| n.0.layer == heart::muscle::Layer::LeftInner).map(|n| *n.1).fold(f64::INFINITY, f64::min);
    let first = e.ventricles.active_ms.iter().copied().fold(f64::INFINITY, f64::min);
    assert!((15.0..=60.0).contains(&(first_left - first)), "left lining after {:.0} ms", first_left - first);

    let e = run("heart.laf_x");
    assert!(e.numbers.qrs_ms < 120.0 && (-90.0..=-45.0).contains(&e.numbers.axis_deg), "front fibres: {} ms {}°", e.numbers.qrs_ms, e.numbers.axis_deg);
    let avl = e.shape("aVL");
    assert!(avl.q > 0.0 && avl.r > avl.q, "front fibres: qR in aVL {avl:?}");
    for lead in INFERIOR {
        let s = e.shape(lead);
        assert!(s.q == 0.0 && s.r > 0.0 && s.s > s.r, "front fibres: rS in {lead} {s:?}");
    }

    let e = run("heart.lpf_x");
    assert!(e.numbers.qrs_ms < 120.0 && (90.0..=180.0).contains(&e.numbers.axis_deg), "rear fibres: {} ms {}°", e.numbers.qrs_ms, e.numbers.axis_deg);
    for lead in ["I", "aVL"] {
        let s = e.shape(lead);
        assert!(s.q == 0.0 && s.r > 0.0 && s.s > s.r, "rear fibres: rS in {lead} {s:?}");
    }
    for lead in ["III", "aVF"] {
        let s = e.shape(lead);
        assert!(s.q > 0.0 && s.r > s.q, "rear fibres: qR in {lead} {s:?}");
    }

    // Both together: late second rise in V1 and the axis of the front fibres.
    let e = run("heart.rbb_x.laf_x");
    assert!(e.numbers.qrs_ms >= 120.0 && e.shape("V1").r2 > 0.1 && e.numbers.axis_deg < -30.0, "right bundle and front fibres: {}°, {:?}", e.numbers.axis_deg, e.shape("V1"));
    // Both parts of the left bundle cut are the left bundle cut.
    assert_eq!(run("heart.laf_x.lpf_x").ventricles.wave, run("heart.lbb_x").ventricles.wave);
}

/// Definitions of the bradycardia guideline (kusumoto).
#[test]
fn av_blocks_meet_the_definitions() {
    let normal = run("heart");
    let e = run("heart.av-node_d80");
    assert!(e.numbers.pr_ms.unwrap() > 200.0 && e.rhythm.kind == Kind::Conducted);
    assert_eq!(e.numbers.qrs_ms, normal.numbers.qrs_ms);

    // Mobitz I: PR grows until one beat is lost. Mobitz II: PR stays the same.
    let e = run("heart.av-node_s");
    let g = e.rhythm.group();
    assert!(e.rhythm.kind == Kind::LongerThenLost && g.last() == Some(&None));
    assert!(g[..g.len() - 1].windows(2).all(|p| p[1] > p[0]));
    let e = run("heart.his_s");
    let g = e.rhythm.group();
    assert!(e.rhythm.kind == Kind::SuddenlyLost && g.last() == Some(&None) && g[..g.len() - 1].windows(2).all(|p| p[1] == p[0]));

    // Nothing passes. Block in the node: narrow and faster. Below it: wide and slower.
    let (node, below) = (run("heart.av-node_x"), run("heart.his_x"));
    assert_eq!((node.rhythm.kind, below.rhythm.kind), (Kind::ReserveNear, Kind::ReserveFar));
    assert!(node.numbers.pr_ms.is_none() && node.numbers.qrs_ms < 120.0 && below.numbers.qrs_ms >= 120.0);
    assert!(below.numbers.rate_bpm < node.numbers.rate_bpm && node.numbers.rate_bpm < 60.0);
    assert_eq!(node.rhythm.atria_bpm, normal.rhythm.atria_bpm);
    // All three bundles cut: the same as a cut bundle of His.
    assert_eq!(run("heart.rbb_x.laf_x.lpf_x").rhythm.kind, Kind::ReserveFar);
    assert_eq!(run("heart.rbb_x.laf_x").rhythm.kind, Kind::Conducted);
    // No sinus beat: no P wave.
    let e = run("heart.sinus-node_x");
    assert!(e.rhythm.kind == Kind::NoSinus && e.rhythm.atria_bpm.is_none());
}

/// Q waves by the place of the scar (bayes).
#[test]
fn scars_give_q_waves() {
    let q = |e: &Effect, lead: &str| {
        let s = e.shape(lead);
        s.q > 0.1 && s.q > s.r / 4.0
    };
    let e = run("heart.old.lad-prox_x");
    for lead in ["V2", "V3", "V4"] {
        assert!(q(&e, lead), "front wall: {lead} {:?}", e.shape(lead));
    }
    let e = run("heart.old.rca-dist_x");
    for lead in ["III", "aVF"] {
        assert!(q(&e, lead), "lower wall: {lead} {:?}", e.shape(lead));
    }
    let e = run("heart.old.lcx-prox_x");
    assert!(["I", "aVL", "V5", "V6"].iter().any(|l| q(&e, l)), "side wall {:?}", e.shapes);
    assert!(e.shape("V1").r > run("heart").shape("V1").r, "side wall: taller R in V1");
    for text in ["heart.old.lad-prox_x", "heart.old.rca-dist_x", "heart.old.lcx-prox_x"] {
        assert!(run(text).numbers.st_mv.iter().all(|v| v.abs() < 0.05), "{text}: no ST change from a scar");
    }
}

/// Minutes: tall T. Days: T turned over (nable).
#[test]
fn t_wave_follows_the_stage() {
    let t = |text: &str| run(text).numbers.t_mv;
    let (normal, early, late) = (t("heart"), t("heart.minutes.lad-mid_x"), t("heart.days.lad-mid_x"));
    for lead in [7, 8, 9] {
        assert!(early[lead] > normal[lead] * 1.1, "{} {} -> {}", LEADS[lead], normal[lead], early[lead]);
    }
    assert!(late[8] < 0.0 && late[9] < 0.0, "T after days {late:?}");
}

#[test]
fn supply_decides_what_changes() {
    // Good bypasses keep the muscle alive at rest, not during effort.
    assert_eq!(run("heart.collaterals.rca-dist_x").muscle_short, 0.0);
    assert!(run("heart.effort.collaterals.rca-dist_x").muscle_short > 0.0);
    // Left-dominant heart: the right artery feeds the right ventricle only.
    let e = run("heart.left-dominant.rca-prox_x");
    assert_eq!(e.muscle_short, 0.0);
    assert!(e.supply.stopped[18..=20].iter().any(|&s| s > 0.0));
    // The way blood takes: segments of the front branch (cerqueira).
    let e = run("heart.lad-prox_x");
    for s in [1, 2, 7, 8, 13, 14, 17] {
        assert!(e.supply.stopped[s] >= 0.99, "segment {s}");
    }
}

/// Gorlin's formula on the flow of the resting heart: a valve of 1 cm² costs 20 to 50 mmHg at the aorta.
#[test]
fn narrow_valve_costs_pressure() {
    let g = |p: u8| run(&format!("heart.aortic-valve_n{p}")).valves[0];
    assert!((g(71).area_cm2 - 1.0).abs() < 0.05 && (20.0..=50.0).contains(&g(71).mean_mmhg), "{:?}", g(71));
    assert!(g(80).mean_mmhg > g(60).mean_mmhg);
    assert!(run("heart").valves.is_empty());
}

#[test]
fn strip_shows_the_rhythm() {
    let e = run("heart.av-node_s");
    let beats = |s: &Effect| {
        let row = &s.strip(9.6, 4.0)[1];
        let top = row.iter().copied().fold(0.0, f64::max);
        row.windows(3).filter(|w| w[1] > 0.7 * top && w[1] >= w[0] && w[1] > w[2]).count()
    };
    assert!(beats(&e) < beats(&run("heart")), "beats are missing");
    assert!(run("heart").strip(10.0, 4.0).iter().all(|r| r.iter().all(|v| v.is_finite() && v.abs() < 4.0)));
}
