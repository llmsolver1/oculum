use super::*;
use crate::work::{self, Kind};

fn runtime(size: (f32, f32)) -> rune::Runtime<AppState> {
    let mut rt = rune::Runtime::new(AppState::new(), crate::view, size, rune::Env::new(true, 1.0));
    settle(&mut rt);
    rt.update(|s, _| s.body.flight = None);
    settle(&mut rt);
    rt
}
fn settle(rt: &mut rune::Runtime<AppState>) {
    rt.frame(1. / 60.);
    rt.settle_all();
    rt.frame(1. / 60.);
}
fn frames() -> usize {
    work::take()[Kind::Frames as usize]
}
/// Drags over the stage and says how many views of the page that took: until the first movement,
/// and from there to the last one.
fn drag(rt: &mut rune::Runtime<AppState>) -> [usize; 2] {
    let (w, h) = (rt.viewport().0, rt.viewport().1);
    let at = |i: usize| (w * 0.5 + i as f32 * 6., h * 0.4 + i as f32);
    rt.state.body.hover = None;
    rt.pointer_down(at(0).0, at(0).1);
    rt.pointer_move(at(2).0, at(2).1);
    rt.frame(1. / 60.);
    let start = frames();
    for i in 3..23 {
        rt.pointer_move(at(i).0, at(i).1);
        rt.frame(1. / 60.);
    }
    [start, frames()]
}

/// The best frame of the page is none: a turn without labels builds no view at all, on the body, in
/// a system, in a structure and in a guide.
#[test]
fn a_turn_without_labels_takes_no_frame_of_the_page() {
    for size in [(1280., 800.), (390., 844.)] {
        for place in ["home", "system", "structure", "guide"] {
            let mut rt = runtime(size);
            rt.check_live_only(false);
            rt.update(move |s, _| {
                match place {
                    "system" => crate::body::atlas_open_system(s, 1),
                    "structure" => crate::body::atlas_open_part(s, catalog().parts.iter().position(|p| p.layer == 5).unwrap(), None, true),
                    "guide" => {
                        zoom::jump(s, zoom::chain_index("knee-surgery").unwrap(), 6);
                        (s.body.zoom.dive, s.body.zoom.paused) = (None, true);
                    }
                    _ => {}
                }
                (s.body.flight, s.body.motion_paused) = (None, true);
            });
            settle(&mut rt);
            let before = (rt.state.body.angles, rt.state.body.zoom.yaw);
            work::take();
            let [start, during] = drag(&mut rt);
            assert!(start <= 3, "{size:?} {place}: {start} views to begin with");
            assert_eq!(during, 0, "{size:?} {place}: views during the turn");
            assert_ne!((rt.state.body.angles, rt.state.body.zoom.yaw), before, "{size:?} {place}: it did turn");
            // The end is one view, and nothing follows.
            rt.pointer_up(700., 340.);
            rt.frame(1. / 60.);
            assert!(frames() >= 1 && !active(), "{size:?} {place}: the end is seen");
        }
    }
}

/// A pointer that passes over the empty stage changes nothing, so it takes no view.
#[test]
fn a_pointer_over_nothing_takes_no_frame() {
    let mut rt = runtime((1280., 800.));
    rt.check_live_only(false);
    rt.pointer_move(640., 300.);
    settle(&mut rt);
    work::take();
    for i in 1..20 {
        rt.pointer_move(640. + i as f32 * 5., 300.);
        rt.frame(1. / 60.);
    }
    assert_eq!(frames(), 0);
}

/// As if the worker had shown the open view: a point on some of its parts that face the reader.
fn picture(s: &mut AppState) {
    let b = &mut s.body;
    let visible = b.visible();
    b.spots = visible
        .iter()
        .step_by(visible.len() / 30 + 1)
        .map(|&i| {
            let [low, high] = catalog().parts[i].bounds;
            wire::Seen { id: i as u32 + 1, at: [0.5; 2], point: std::array::from_fn(|k| (low[k] + high[k]) * 0.5), area: 100 }
        })
        .collect();
    (b.ids, b.size) = (vec![0], [1, 1]);
    b.presented_view = b.view_key();
    b.spots_view = b.presented_view;
    b.spots_news += 1;
}
fn labelled() -> rune::Runtime<AppState> {
    let mut rt = runtime((1280., 800.));
    rt.check_live_only(false);
    rt.update(|s, _| {
        crate::body::atlas_open_system(s, 1);
        (s.body.flight, s.body.motion_paused, s.ui.atlas_labels) = (None, true, true);
        picture(s);
    });
    settle(&mut rt);
    rt
}

/// With labels on, a turn takes no view either: names and lines hang on live values.
#[test]
fn labels_follow_a_turn_without_a_view() {
    let mut rt = labelled();
    let before = atlas::annotations::places();
    assert!(before.len() >= 4, "{before:?}");
    work::take();
    let [_, during] = drag(&mut rt);
    let after = atlas::annotations::places();
    let moved = after.iter().filter(|(id, p)| before.get(id).is_some_and(|q| (p[0] - q[0]).hypot(p[1] - q[1]) > 1.)).count();
    assert!(moved >= 2, "{moved} labels moved: {before:?} {after:?}");
    assert_eq!(during, 0, "views during the turn");
    // They stay buttons with their names, where they are drawn.
    for id in after.keys() {
        assert!(!rt.find_all_by_role("button", &atlas::annotations::called(*id)).is_empty(), "no button for {id}");
    }
}

/// Names fade in and settle without views as well: one view builds them, and that is all.
#[test]
fn labels_fade_without_views() {
    let mut rt = labelled();
    // Another system: all names are new.
    rt.update(|s, _| {
        crate::body::atlas_open_system(s, 4);
        s.body.flight = None;
        picture(s);
    });
    rt.frame(1. / 60.);
    let shown = || atlas::annotations::places().values().map(|p| p[2]).sum::<f32>();
    let begin = shown();
    work::take();
    for _ in 0..80 {
        // They keep real time.
        std::thread::sleep(std::time::Duration::from_millis(5));
        // In the browser the app is woken for this after a view (`annotations::wake`).
        rt.update_if(|s, tx| labels(s, tx));
        rt.frame(1. / 60.);
    }
    assert!(shown() > begin + 1., "{begin} to {}", shown());
    assert_eq!(frames(), 0);
}

/// What does hang on the camera gets its views.
#[test]
fn a_name_beside_the_pointer_needs_a_view() {
    let mut s = AppState::new();
    s.body.flight = None;
    assert!(free(&s));
    s.body.hover = Some(3);
    assert!(!free(&s));
    s.body.hover = None;
    s.ui.sheet = Some(crate::shell::SheetKind::Help);
    assert!(!free(&s));
}

/// The ruler follows a wheel when it has stopped.
#[test]
fn a_wheel_is_seen_once_at_its_end() {
    let mut rt = runtime((1280., 800.));
    rt.check_live_only(false);
    let half = rt.state.body.half;
    rt.state.body.hover = None;
    work::take();
    for _ in 0..5 {
        rt.wheel_event(WheelEvent::new(0., 40.).at(640., 300.));
        rt.frame(1. / 60.);
        // The end is a matter of real time, and a busy machine must not reach it here.
        rt.state.body.moving_until += 60_000;
    }
    assert!(rt.state.body.half < half && active());
    assert_eq!(frames(), 0);
    let now = rt.state.body.moving_until;
    assert!(!ended(&rt.state.body, now - 1) && ended(&rt.state.body, now));
}

/// Rune builds the view after quiet movements in debug builds and compares it with the screen.
#[test]
fn nothing_on_the_screen_is_stale_after_a_quiet_movement() {
    for labels in [false, true] {
        let mut rt = if labels { labelled() } else { runtime((1280., 800.)) };
        rt.check_live_only(true);
        for _ in 0..3 {
            // Its check waits for a quarter of a second without a view.
            for _ in 0..20 {
                rt.frame(1. / 60.);
            }
            drag(&mut rt);
            rt.pointer_up(700., 340.);
            rt.frame(1. / 60.);
        }
        assert!(rt.live_only_warnings().is_empty(), "labels {labels}: {:?}", rt.live_only_warnings());
    }
}

/// One finger: down, some places, up.
fn finger(rt: &mut rune::Runtime<AppState>, way: &[(f32, f32)], up: bool) {
    use rune::TouchPhase::*;
    thread_local! { static TIME: std::cell::Cell<f64> = const { std::cell::Cell::new(10.) }; }
    let time = || TIME.replace(TIME.get() + 0.02);
    // Two taps in a row are not a double tap.
    TIME.set(TIME.get() + 2.);
    rt.touch(1, Started, way[0].0, way[0].1, time());
    for p in &way[1..] {
        rt.touch(1, Moved, p.0, p.1, time());
        rt.frame(1. / 60.);
    }
    if up {
        let end = way[way.len() - 1];
        rt.touch(1, Ended, end.0, end.1, time());
        rt.frame(1. / 60.);
    }
}

/// The body follows a finger from the first point it moves, not only after the eight that tell a tap
/// from a drag.
#[test]
fn a_finger_turns_the_body_from_its_first_point() {
    for size in [(1180., 820.), (820., 1180.), (390., 844.)] {
        for guide in [false, true] {
            let mut rt = runtime(size);
            rt.update(move |s, _| {
                if guide {
                    zoom::jump(s, zoom::chain_index("knee-surgery").unwrap(), 6);
                    (s.body.zoom.dive, s.body.zoom.paused) = (None, true);
                }
                s.body.flight = None;
            });
            settle(&mut rt);
            let seen = |rt: &rune::Runtime<AppState>| if guide { rt.state.body.zoom.yaw } else { rt.state.body.angles[0] };
            let at = (size.0 * 0.5, size.1 * 0.4);
            let mut last = seen(&rt);
            finger(&mut rt, &[at, (at.0 + 1., at.1)], false);
            for i in 2..14 {
                assert_ne!(seen(&rt), last, "{size:?} guide {guide}: no turn at point {}", i - 1);
                last = seen(&rt);
                rt.touch(1, rune::TouchPhase::Moved, at.0 + i as f32, at.1, 100. + i as f64 * 0.016);
                rt.frame(1. / 60.);
            }
        }
    }
}

/// A fingertip rolls a little in a tap. It still opens what it touches, and the body stays.
#[test]
fn a_tap_that_rolls_is_still_a_tap() {
    let mut rt = runtime((1180., 820.));
    let part = catalog().parts.iter().position(|p| p.layer == 5).unwrap();
    rt.update(move |s, _| {
        picture(s);
        s.body.ids = vec![part as u16 + 1];
    });
    settle(&mut rt);
    let (at, before) = ((590., 330.), rt.state.body.angles);
    let hit = rt.state.body.hit(at.0, at.1, 1180., 820.);
    assert_eq!(hit, Some(part), "the test points at it: {:?} {:?}", rt.state.body.ids, rt.state.body.current_frame());
    finger(&mut rt, &[at, (at.0 + 3., at.1 + 1.), (at.0 + 5., at.1 + 2.)], true);
    assert!(rt.state.body.only.is_some(), "the structure is open: {before:?} {:?}", rt.state.body.angles);
    assert!(!rt.state.body.dragging);
}

/// Two fingers zoom as before, also when the first has begun to turn, and nothing opens.
#[test]
fn a_pinch_after_the_first_finger_has_moved() {
    use rune::TouchPhase::*;
    let mut rt = runtime((1180., 820.));
    let (half, only) = (rt.state.body.half, rt.state.body.only.clone());
    rt.touch(1, Started, 560., 400., 1.);
    rt.touch(1, Moved, 556., 400., 1.02);
    rt.touch(2, Started, 640., 400., 1.03);
    for i in 1..12 {
        let d = i as f32 * 10.;
        rt.touch(1, Moved, 556. - d, 400., 1.03 + i as f64 * 0.02);
        rt.touch(2, Moved, 640. + d, 400., 1.04 + i as f64 * 0.02);
        rt.frame(1. / 60.);
    }
    rt.touch(1, Ended, 446., 400., 2.);
    rt.touch(2, Ended, 750., 400., 2.01);
    rt.frame(1. / 60.);
    assert!(rt.state.body.half < half * 0.8, "{} of {half}", rt.state.body.half);
    assert_eq!(rt.state.body.only, only);
    assert!(!rt.state.body.dragging);
}

/// A finger on a list or on the text of a card scrolls that, and the picture behind it stays.
#[test]
fn a_finger_scrolls_the_lists_beside_the_stage() {
    // The left rail with the systems, in a window too low for all of them.
    let mut rt = runtime((1180., 420.));
    let row = |rt: &rune::Runtime<AppState>, i: usize| rt.find_all_by_role("button", ATLAS_SYSTEMS[i].title).first().unwrap().rect;
    let (before, angles) = (row(&rt, 1), rt.state.body.angles);
    let at = |r: [f32; 4]| (r[0] + 40., r[1] + r[3] * 0.5);
    let (x, y) = at(row(&rt, 3));
    finger(&mut rt, &[(x, y), (x, y - 6.), (x, y - 20.), (x, y - 50.), (x, y - 80.)], true);
    settle(&mut rt);
    assert!(row(&rt, 1)[1] < before[1] - 12., "the rail scrolls: {before:?} {:?}", row(&rt, 1));
    assert_eq!(rt.state.body.angles, angles, "the body does not turn");
    assert_eq!(rt.state.body.atlas_system, None, "nothing is opened by scrolling");

    // The text of a step of a guide.
    let mut rt = runtime((1180., 420.));
    rt.update(|s, _| {
        zoom::jump(s, zoom::chain_index("knee-surgery").unwrap(), 6);
        (s.body.zoom.dive, s.body.zoom.paused) = (None, true);
    });
    settle(&mut rt);
    let text = |rt: &rune::Runtime<AppState>| {
        let mut long: Vec<_> = rt.elements().into_iter().filter(|e| !e.inert && e.visible[2] > 120. && e.visible[3] > 14. && e.visible[0] > 760. && e.text.as_ref().is_some_and(|t| t.len() > 40)).collect();
        long.sort_by_key(|e| std::cmp::Reverse(e.text.as_ref().unwrap().len()));
        long.into_iter().next().expect("the card has text")
    };
    let card = text(&rt);
    let yaw = (rt.state.body.zoom.yaw, rt.state.body.zoom.pitch);
    let (x, y) = (card.visible[0] + card.visible[2] * 0.5, card.visible[1] + card.visible[3] * 0.5);
    let words = card.text.clone();
    let top = |rt: &rune::Runtime<AppState>| rt.elements().into_iter().find(|e| e.text == words).unwrap().rect[1];
    let before = top(&rt);
    finger(&mut rt, &[(x, y), (x, y - 6.), (x, y - 20.), (x, y - 50.), (x, y - 80.)], true);
    settle(&mut rt);
    assert!(top(&rt) < before - 12., "the card scrolls: {before} {}, {:?} {:?} {words:?}", top(&rt), card.rect, card.visible);
    assert_eq!((rt.state.body.zoom.yaw, rt.state.body.zoom.pitch), yaw, "the guide does not turn");
}
