//! Known lesions of the way of seeing. The expected fields are written from the sources, not from the model.

use oculum_pathways::why::source_by_key;
use oculum_pathways::{State, eye};
use oculum_vision::evaluate_field;

/// Is a point of the field lost? `x`, `y` in degrees, right and up; `r`: distance from the fixation point.
type Lost = fn(x: f64, y: f64, r: f64) -> bool;

struct Case {
    state: &'static str,
    /// Expected loss in the field of the right and of the left eye.
    right: Lost,
    left: Lost,
    /// Eye with the weaker light signal: 0 right, 1 left.
    weaker: Option<usize>,
    sources: &'static [&'static str],
}

const ALL: Lost = |_, _, _| true;
const NONE: Lost = |_, _, _| false;

const CASES: [Case; 24] = [
    // Arteries of the eye
    Case { state: "eye.cra-r_x", right: ALL, left: NONE, weaker: Some(0), sources: &["hayreh-crao"] },
    Case { state: "eye.cilioretinal-r.cra-r_x", right: |_, _, r| r > 7.0, left: NONE, weaker: Some(0), sources: &["hayreh-crao", "justice"] },
    Case { state: "eye.oa-r_x", right: ALL, left: NONE, weaker: Some(0), sources: &["hayreh-pca"] },
    // Upper temporal retina: lower nasal field; also the part between fovea and disc.
    Case { state: "eye.a-ut-r_x", right: |x, y, r| y < 0.0 && (x < 0.0 || r < 20.0), left: NONE, weaker: Some(0), sources: &["hayreh-brao"] },
    Case { state: "eye.a-lt-l_x", right: NONE, left: |x, y, r| y > 0.0 && (x > 0.0 || r < 20.0), weaker: Some(1), sources: &["hayreh-brao"] },
    // Lower half of the field: the commonest halves lost when the ciliary arteries fail at the disc.
    Case { state: "eye.ring-u-r_x", right: |_, y, _| y < 0.0, left: NONE, weaker: Some(0), sources: &["hayreh-aion", "hayreh-pca"] },
    // Nerve
    Case { state: "eye.fib-m-l_x", right: NONE, left: |_, _, r| r < 7.0, weaker: Some(1), sources: &["keltner"] },
    Case { state: "eye.fib-l-r_x", right: |x, y, r| y > 0.0 && r > 7.0 && (x < 0.0 || r < 20.0), left: NONE, weaker: Some(0), sources: &["garway-heath"] },
    Case { state: "eye.nerve-r_x", right: ALL, left: NONE, weaker: Some(0), sources: &["keltner", "kardon-light"] },
    // Chiasm
    Case { state: "eye.junction-r_x", right: ALL, left: |x, y, _| x < 0.0 && y > 0.0, weaker: Some(0), sources: &["karanjia", "horton-knee"] },
    Case { state: "eye.crossing_x", right: |x, _, _| x > 0.0, left: |x, _, _| x < 0.0, weaker: None, sources: &["horton-knee"] },
    Case { state: "eye.side-r_x", right: |x, _, _| x < 0.0, left: NONE, weaker: Some(0), sources: &["oconnell"] },
    Case { state: "eye.side-l_x.side-r_x", right: |x, _, _| x < 0.0, left: |x, _, _| x > 0.0, weaker: None, sources: &["oconnell"] },
    // Behind the chiasm. A lesion of one tract weakens the light signal of the opposite eye.
    Case { state: "eye.tract-l_x", right: |x, _, _| x > 0.0, left: |x, _, _| x > 0.0, weaker: Some(0), sources: &["zhang", "kardon-tract"] },
    Case { state: "eye.tract-r_x", right: |x, _, _| x < 0.0, left: |x, _, _| x < 0.0, weaker: Some(1), sources: &["zhang", "kardon-tract"] },
    Case { state: "eye.lgn-l_x", right: |x, _, _| x > 0.0, left: |x, _, _| x > 0.0, weaker: None, sources: &["zhang", "kardon-light"] },
    Case { state: "eye.rad-l-l_x", right: |x, y, _| x > 0.0 && y > 0.0, left: |x, y, _| x > 0.0 && y > 0.0, weaker: None, sources: &["barton"] },
    Case { state: "eye.rad-u-r_x", right: |x, y, _| x < 0.0 && y < 0.0, left: |x, y, _| x < 0.0 && y < 0.0, weaker: None, sources: &["zhang", "barton"] },
    // Cortex
    Case { state: "eye.pca-l_x", right: |x, _, r| x > 0.0 && r > 7.0, left: |x, _, r| x > 0.0 && r > 7.0, weaker: None, sources: &["horton-sparing", "mcfadzean"] },
    Case { state: "eye.pole-single.pca-l_x", right: |x, _, _| x > 0.0, left: |x, _, _| x > 0.0, weaker: None, sources: &["horton-sparing"] },
    // The bank alone: neither the macula at the tip nor the outermost field at the front end.
    Case { state: "eye.v1-u-l_x", right: |x, y, r| x > 0.0 && y < 0.0 && r > 7.0 && r < 60.0, left: |x, y, r| x > 0.0 && y < 0.0 && r > 7.0, weaker: None, sources: &["horton-map"] },
    Case { state: "eye.v1-tip-l_x", right: |x, _, r| x > 0.0 && r < 7.0, left: |x, _, r| x > 0.0 && r < 7.0, weaker: None, sources: &["newman-wasser", "horton-map"] },
    // Only the eye on that side sees the outermost field.
    Case { state: "eye.v1-front-l_x", right: |x, _, r| x > 0.0 && r > 60.0, left: NONE, weaker: None, sources: &["horton-map", "miki", "lepore"] },
    Case { state: "eye.pca-l_x.pca-r_x.mca-l_x.mca-r_x", right: ALL, left: ALL, weaker: None, sources: &["horton-sparing", "kardon-light"] },
];

/// Points inside the pieces of the field, away from their borders, the blind spot and the strip beside it.
fn points() -> impl Iterator<Item = (f64, f64)> {
    let r = [3.0, 11.0, 17.0, 26.0, 40.0, 52.0, 70.0, 85.0];
    let a = [12.0, 35.0, 60.0, 80.0];
    r.into_iter().flat_map(move |r| {
        a.into_iter().flat_map(move |a: f64| [a, 180.0 - a, 180.0 + a, 360.0 - a]).map(move |a| (r * a.to_radians().cos(), r * a.to_radians().sin()))
    })
}

#[test]
fn fields_match_the_sources() {
    let mut wrong = Vec::new();
    for case in &CASES {
        assert!(case.sources.iter().all(|s| source_by_key(s).is_some()), "{}: source", case.state);
        let e = eye::effect(&State::parse(case.state).unwrap_or_else(|| panic!("{}", case.state)));
        for (i, lost) in [case.right, case.left].into_iter().enumerate() {
            for (x, y) in points() {
                let r = x.hypot(y);
                let got = evaluate_field(&e.fields[i], x, y, 0.0);
                let near_disc = (x.abs() - 12.0).abs() < 8.0 && y.abs() < 6.0;
                // The two borders of the sparing and of the arch are given in the sources only roughly.
                if !got.in_field || near_disc {
                    continue;
                }
                if (got.transmission < 0.5) != lost(x, y, r) {
                    wrong.push(format!("{} eye {i} at {x:.0},{y:.0}: {:.2}", case.state, got.transmission));
                }
            }
        }
        if e.pupils.weaker.map(|w| w.0) != case.weaker {
            wrong.push(format!("{}: weaker light signal {:?}", case.state, e.pupils.weaker));
        }
    }
    assert!(wrong.is_empty(), "{} points differ:\n{}", wrong.len(), wrong.join("\n"));
}

/// Light in the right / left eye, reaction of the right / left pupil.
#[test]
fn pupils_match_the_sources() {
    let cases: [(&str, [[bool; 2]; 2], &str); 8] = [
        ("eye", [[true, true], [true, true]], "kardon-light"),
        // Nerve: neither pupil answers to this eye, both answer to the other.
        ("eye.nerve-r_x", [[false, false], [true, true]], "kardon-light"),
        ("eye.nerve-l_x.nerve-r_x", [[false, false], [false, false]], "kardon-light"),
        // Third nerve: one pupil answers to neither eye.
        ("eye.third-r_x", [[false, true], [false, true]], "kerr"),
        ("eye.iris-l_x", [[true, false], [true, false]], "kardon-light"),
        // One side of the midbrain is enough for both pupils.
        ("eye.pretectal-l_x", [[true, true], [true, true]], "kawasaki"),
        ("eye.pretectal-l_x.pretectal-r_x", [[false, false], [false, false]], "kardon-light"),
        // Blind from the cortex, light reaction kept.
        ("eye.pole-single.pca-l_x.pca-r_x", [[true, true], [true, true]], "kardon-light"),
    ];
    for (text, expected, source) in cases {
        assert!(source_by_key(source).is_some());
        let p = eye::effect(&State::parse(text).unwrap()).pupils;
        assert_eq!(p.reaction.map(|r| r.map(|v| v > 0.2)), expected, "{text}: {:?}", p.reaction);
    }
    // A lesion of the midbrain before the pupil nucleus: weaker light signal of the opposite eye, full fields.
    let e = eye::effect(&State::parse("eye.pretectal-r_x").unwrap());
    assert_eq!(e.pupils.weaker.map(|w| w.0), Some(1));
    assert!(e.cells.iter().all(|c| c.1 == 1.0));
    // Damaged third nerve: no difference of the light signal.
    assert_eq!(eye::effect(&State::parse("eye.third-r_x").unwrap()).pupils.weaker, None);
}

#[test]
fn layers_of_the_retina_fail_by_their_own_artery() {
    let left = |text: &str, key: &str| {
        let s = State::parse(text).unwrap();
        eye::effect(&s).left[s.network().index(key).unwrap()]
    };
    // Central artery: inner layers only. Ciliary arteries: light cells only. Ophthalmic artery: both.
    assert_eq!((left("eye.cra-r_x", "inner-ut-r"), left("eye.cra-r_x", "outer-t-r")), (0.0, 1.0));
    assert_eq!((left("eye.pca-t-r_x", "inner-ut-r"), left("eye.pca-t-r_x", "outer-t-r")), (1.0, 0.0));
    assert_eq!((left("eye.oa-r_x", "inner-ut-r"), left("eye.oa-r_x", "outer-t-r")), (0.0, 0.0));
    let red = |text: &str| eye::effect(&State::parse(text).unwrap()).red_spot;
    assert_eq!(red("eye.cra-r_x"), [true, false]);
    assert_eq!(red("eye.oa-r_x"), [false, false]);
    assert_eq!(red("eye.a-ut-r_x"), [false, false]);
}

/// Partial damage gives partial loss, and never more loss for less damage.
#[test]
fn loss_grows_with_the_damage() {
    let mut last = 1.1;
    for p in [10, 30, 50, 70, 90] {
        let e = eye::effect(&State::parse(&format!("eye.nerve-r_w{p}")).unwrap());
        let t = evaluate_field(&e.fields[0], -30.0, 10.0, 0.0).transmission;
        assert!((t - (1.0 - f64::from(p) / 100.0)).abs() < 1e-6 && t < last, "{p} %: {t}");
        last = t;
    }
}
