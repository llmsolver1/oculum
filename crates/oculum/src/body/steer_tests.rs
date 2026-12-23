use super::*;
use crate::work::{self, Kind};

fn runtime(size: (f32, f32)) -> rune::Runtime<AppState> {
    atlas::end_intro();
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
