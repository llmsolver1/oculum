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
            assert_eq!(work::take(), [0; 3], "{size:?} {place}: parts, choices, views");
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
