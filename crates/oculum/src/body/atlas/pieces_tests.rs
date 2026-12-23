use super::*;
use crate::work;

fn runtime(size: (f32, f32)) -> rune::Runtime<AppState> {
    intro::finish();
    let mut rt = rune::Runtime::new(AppState::new(), crate::view, size, rune::Env::new(true, 1.0));
    settle(&mut rt);
    rt
}
fn settle(rt: &mut rune::Runtime<AppState>) {
    rt.frame(1. / 60.);
    rt.settle_all();
    rt.frame(1. / 60.);
}
/// The pieces that one change makes anew.
fn after(rt: &mut rune::Runtime<AppState>, change: impl FnOnce(&mut AppState) + 'static) -> Vec<&'static str> {
    work::pieces();
    rt.update(move |s, _| change(s));
    settle(rt);
    work::pieces()
}
fn heart(s: &mut AppState) {
    let i = catalog().parts.iter().position(|p| p.layer == 5).unwrap();
    crate::body::atlas_open_part(s, i, None, true);
    s.body.flight = None;
}

/// A turn builds nothing, visits no part and makes no choice, wherever it happens.
#[test]
fn a_turn_builds_no_piece_again() {
    for size in [(1280., 800.), (390., 844.)] {
        for place in ["home", "system", "structure", "guide"] {
            let mut rt = runtime(size);
            after(&mut rt, move |s| match place {
                "system" => crate::body::atlas_open_system(s, 1),
                "structure" => heart(s),
                "guide" => {
                    let i = zoom::chain_index("knee-surgery").unwrap();
                    zoom::jump(s, i, 6);
                    (s.body.zoom.dive, s.body.zoom.paused) = (None, true);
                }
                _ => s.body.flight = None,
            });
            settle(&mut rt);
            work::take();
            for i in 1..=20 {
                let made = after(&mut rt, move |s| {
                    let b = &mut s.body;
                    let turn = i as f32 * 0.02;
                    b.angles = [turn, turn * 0.3];
                    (b.zoom.yaw, b.zoom.pitch) = (turn, turn * 0.3);
                });
                assert!(made.is_empty(), "{size:?} {place}: {made:?}");
            }
            assert_eq!(work::take()[..3], [0; 3], "{size:?} {place}: parts, choices, views");
        }
    }
}

/// Each input makes the pieces that show it, and no others.
#[test]
fn each_input_makes_its_own_pieces() {
    type Change = (&'static str, fn(&mut AppState), &'static [&'static str]);
    let changes: [Change; 8] = [
        ("figure", |s| s.body.variant = 1, &["atlas-rail", "atlas-top"]),
        ("title", |s| s.body.atlas_title = Some("Another".into()), &["atlas-rail", "reading-card"]),
        ("folded rail", |s| s.ui.atlas_rail_folded = true, &["atlas-rail"]),
        ("rail section", |s| s.ui.atlas_sections ^= 1, &["atlas-rail", "reading-card"]),
        ("notes", |s| s.body.disclosure ^= 1, &["reading-card"]),
        ("labels", |s| s.ui.atlas_labels = true, &["atlas-controls", "atlas-hint"]),
        ("zoom", |s| s.body.half *= 0.5, &["atlas-controls"]),
        ("pause", |s| s.body.motion_paused = true, &["atlas-controls"]),
    ];
    for (name, change, expected) in changes {
        let mut rt = runtime((1280., 800.));
        after(&mut rt, heart);
        assert_eq!(after(&mut rt, change), expected, "{name}");
    }
}

/// Turns the home view for the test below, which reads what Rune says about it.
#[test]
#[ignore = "run by unchanged_pieces_are_copied_when_painted"]
fn a_turn_to_look_at() {
    let mut rt = runtime((1280., 800.));
    for i in 1..=10 {
        after(&mut rt, move |s| s.body.angles = [i as f32 * 0.02, 0.]);
    }
}

/// Rune copies a subtree that has not changed instead of painting it again. That is most of what a
/// frame costs, and it works only for pieces that are not built anew.
#[test]
fn unchanged_pieces_are_copied_when_painted() {
    let out = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "body::atlas::pieces::tests::a_turn_to_look_at", "--ignored", "--nocapture"])
        .env("RUNE_PAINT_KEEP_LOG", "1")
        .output()
        .unwrap();
    assert!(out.status.success());
    let log = String::from_utf8_lossy(&out.stderr);
    // "rune: paint keep: 91 of 112 nodes copied (…"
    let frames: Vec<(usize, usize)> = log
        .lines()
        .filter_map(|l| {
            let (copied, rest) = l.strip_prefix("rune: paint keep: ")?.split_once(" of ")?;
            Some((copied.parse().ok()?, rest.split_once(" nodes copied")?.0.parse().ok()?))
        })
        .collect();
    let turns = &frames[frames.len().saturating_sub(10)..];
    assert_eq!(turns.len(), 10, "{log}");
    for (copied, all) in turns {
        assert!(copied * 100 >= all * 75, "{copied} of {all} elements copied");
    }
}
