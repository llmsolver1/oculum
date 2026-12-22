//! Input and navigation through the real event path: key hook, pointer, wheel.
use super::*;
use crate::state::AppState;

fn system(key: &str) -> usize {
    ATLAS_SYSTEMS.iter().position(|s| s.key == key).unwrap()
}
fn part(layer: usize, name: &str) -> usize {
    catalog()
        .parts
        .iter()
        .position(|p| p.layer == layer && p.primary() && p.name.eq_ignore_ascii_case(name))
        .unwrap_or_else(|| panic!("no {name} on layer {layer}"))
}
type Rt = rune::Runtime<AppState>;
fn desktop() -> Rt {
    let mut rt = rune::Runtime::new(AppState::new(), crate::view, (1280.0, 800.0), rune::Env::new(true, 1.0));
    settle(&mut rt);
    rt
}
fn settle(rt: &mut Rt) {
    rt.frame(1.0 / 60.0);
    rt.settle_all();
    rt.frame(1.0 / 60.0);
}
fn press(rt: &mut Rt, text: &str) {
    let ev = rune::KeyEvent { key: rune::Key::Text(text.into()), mods: rune::Mods::default() };
    rt.update(|s, tx| {
        crate::on_key(s, &ev, tx);
    });
    settle(rt);
}
/// A picture is on the stage, so camera flights run.
fn live(b: &mut Body) {
    b.ids = vec![0; 4];
    b.size = [1, 1];
}
/// Where the section plane lies along its axis, in metres.
fn plane(b: &Body) -> f32 {
    b.pivot[b.plane.unsigned_abs() as usize - 1] + b.cut / 1000.
}

/// STATE-1: input during a flight must not move the anatomical section.
#[test]
fn input_during_a_flight_keeps_the_section_where_it_was_placed() {
    for (chain, c) in zoom::chains().iter().enumerate() {
        for level in (0..c.levels.len()).filter(|&i| c.levels[i].cut.is_some()) {
            for elapsed in [0.05, 0.15, 0.3] {
                for input in ["wheel", "drag", "pinch", "pan"] {
                    let mut rt = desktop();
                    live(&mut rt.state.body);
                    atlas_open_system(&mut rt.state, system("cardiovascular"));
                    rt.state.body.flight = None;
                    zoom::open_at(&mut rt.state, chain, level);
                    rt.state.body.zoom.dive = None;
                    let placed = plane(&rt.state.body);
                    rt.state.body.flight.as_mut().unwrap().elapsed = elapsed;
                    settle(&mut rt);
                    rt.pointer_move(640., 300.);
                    match input {
                        "wheel" => {
                            rt.wheel_event(rune::WheelEvent::new(0., 100.).ticks(Some(1.)).at(640., 300.));
                        }
                        "drag" => {
                            rt.pointer_down(640., 300.);
                            rt.pointer_move(700., 320.);
                            rt.pointer_up(700., 320.);
                        }
                        "pinch" => rt.state.body.interrupt(),
                        _ => {
                            rt.state.body.interrupt();
                            rt.state.body.pan_by(40., 10., 1280., 800.);
                        }
                    }
                    settle(&mut rt);
                    let now = plane(&rt.state.body);
                    assert!((now - placed).abs() < 1e-5, "{} level {level}, {input} at {elapsed}s: {placed} -> {now}", c.key);
                }
            }
        }
    }
}

/// STATE-2: a second click during the flight must not strand the camera.
#[test]
fn a_double_click_rests_where_a_single_click_does() {
    let mut rt = desktop();
    let ventricle = part(5, "left ventricle");
    rt.state.body.ids = (ventricle as u32 + 1).to_le_bytes().to_vec();
    rt.state.body.size = [1, 1];
    rt.state.body.presented_view = rt.state.body.view_key();
    settle(&mut rt);
    rt.pointer_move(640., 300.);
    rt.pointer_down(640., 300.);
    rt.pointer_up(640., 300.);
    settle(&mut rt);
    let target = rt.state.body.half;
    assert!(target < 0.2, "the heart fills the view");
    rt.state.body.flight.as_mut().unwrap().elapsed = 0.12;
    rt.pointer_down(640., 300.);
    rt.pointer_up(640., 300.);
    settle(&mut rt);
    assert_eq!(rt.state.body.half, target);
    assert!(rt.state.body.flight.is_some(), "the flight goes on");
}

#[test]
fn a_zoom_button_during_a_flight_scales_the_destination() {
    let mut s = AppState::new();
    live(&mut s.body);
    atlas_open_part(&mut s, part(5, "left ventricle"), None, true);
    let target = s.body.half;
    s.body.flight.as_mut().unwrap().elapsed = 0.12;
    let before = s.body.pose();
    atlas_zoom(&mut s, true);
    assert!((s.body.half - target / 1.24).abs() < 1e-5);
    for (a, b) in before.into_iter().zip(s.body.pose()) {
        assert!((a - b).abs() < 1e-5, "no jump");
    }
}

/// STATE-3: a layer switched off elsewhere must not hide what is opened next.
#[test]
fn an_opened_structure_is_visible_after_its_layer_was_hidden() {
    for layer in 0..LAYER_COUNT {
        let Some(id) = catalog().parts.iter().position(|p| p.layer == layer && p.primary()) else {
            continue;
        };
        let mut s = AppState::new();
        s.body.toggle_atlas_layer(layer);
        shell_open_part(&mut s, id);
        assert!(s.body.visible().contains(&id), "layer {layer}: {}", catalog().parts[id].name);
    }
    // Next structure in a mixed group: its layer is shown again.
    let mut s = AppState::new();
    atlas_open_part(&mut s, part(5, "left ventricle"), None, true);
    s.body.toggle_atlas_layer(5);
    atlas_deeper(&mut s);
    assert!(s.body.visible().contains(&s.body.selected.unwrap()));
}

/// STATE-5: after a switch, nothing on the stage belongs to the other body.
#[test]
fn a_variant_switch_never_keeps_the_other_bodys_organs() {
    for (from, layer) in [(0u8, 13usize), (1, 18)] {
        let other = |s: &AppState| s.body.visible().iter().any(|&i| catalog().parts[i].layer == layer);
        let mut s = AppState::new();
        atlas_set_variant(&mut s, from);
        atlas_open_system(&mut s, system("reproductive"));
        let id = catalog().parts.iter().position(|p| p.layer == layer && p.primary()).unwrap();
        atlas_open_part(&mut s, id, None, true);
        assert!(other(&s));
        // Inside a guide opened from that organ.
        let mut guide = AppState::new();
        atlas_set_variant(&mut guide, from);
        atlas_open_part(&mut guide, id, None, true);
        zoom::open_at(&mut guide, zoom::chain_index("lung").unwrap(), 2);
        for (name, s) in [("organ", &mut s), ("guide", &mut guide)] {
            atlas_set_variant(s, 1 - from);
            assert!(!other(s), "{name}: from {from}");
            atlas_up(s);
            zoom::leave(&mut s.body);
            assert!(!other(s), "{name}: after Back from {from}");
        }
    }
    // An organ both bodies have stays open.
    let mut s = AppState::new();
    atlas_open_part(&mut s, part(5, "left ventricle"), None, true);
    let group = s.body.only.clone();
    atlas_set_variant(&mut s, 1);
    assert_eq!(s.body.only, group);
}

/// STATE-7: Back in a guide retraces the steps taken, wherever it was entered.
#[test]
fn back_in_a_guide_retraces_the_steps() {
    let guide = zoom::chain_index("knee-surgery").unwrap();
    let mut s = AppState::new();
    zoom::jump(&mut s, guide, 6);
    zoom::goto(&mut s, 4);
    zoom::deeper(&mut s);
    zoom::deeper(&mut s);
    assert_eq!(s.body.zoom.level, 6);
    let mut seen = Vec::new();
    while s.body.zoom.active {
        seen.push(s.body.zoom.level);
        zoom::up(&mut s);
        assert!(seen.len() < 9);
    }
    assert_eq!(seen, [6, 5, 4, 6]);
}

/// STATE-8: the F key and the on-screen button do the same thing.
#[test]
fn f_recentres_a_section_and_a_scene_like_the_button() {
    for level in ["heart-chambers", "left-ventricle-wall"] {
        let state = |rt: &Rt| {
            let (b, z) = (&rt.state.body, &rt.state.body.zoom);
            ([b.half, b.angles[0], b.angles[1], b.pan[0], b.pan[1], b.cut], [z.yaw, z.pitch, z.zoom], z.pan)
        };
        let mut rest = None;
        for key in [true, false] {
            let mut rt = desktop();
            zoom::open_named(&mut rt.state, "heart", level);
            rt.state.body.zoom.dive = None;
            settle(&mut rt);
            let start = state(&rt);
            let b = &mut rt.state.body;
            (b.angles, b.half, b.pan) = ([0.9, 0.3], b.half * 1.7, [0.1, 0.2]);
            (b.zoom.yaw, b.zoom.pitch, b.zoom.zoom, b.zoom.pan) = (0.7, 0.2, -0.8, [0.1, 0.1]);
            settle(&mut rt);
            if key {
                press(&mut rt, "f");
            } else {
                rt.click_by_role("button", "Recenter this view");
                settle(&mut rt);
            }
            if level == "heart-chambers" {
                assert_eq!(state(&rt).0, start.0);
            }
            assert_eq!(state(&rt).1, [0.; 3]);
            assert_eq!(state(&rt).2, [0.; 2]);
            let now = state(&rt);
            assert_eq!(*rest.get_or_insert(now), now, "{level}");
        }
    }
}

/// STATE-10: saving in the body atlas says so, and the notice goes away.
#[test]
fn saving_in_the_atlas_shows_a_notice_that_expires() {
    let mut rt = desktop();
    assert!(rt.state.body.active);
    press(&mut rt, "s");
    let shown = |rt: &Rt| {
        rt.elements().iter().any(|e| {
            [e.label.as_deref(), e.text.as_deref()].into_iter().flatten().any(|l| l.contains("Saved this moment"))
        })
    };
    assert!(shown(&rt));
    for (t, left) in [(1_000., 1), (1_007., 1), (1_009., 0)] {
        rt.update(|s, tx| {
            crate::poll(s, t, tx);
        });
        settle(&mut rt);
        assert_eq!(rt.state.toasts.len(), left, "after {t} s");
    }
}

/// STATE-13: one gesture zooms every stage by the same amount, towards the pointer.
#[test]
fn a_wheel_gesture_zooms_every_stage_alike() {
    for (ticks, dx, dy, precise) in [(Some(1.), 0., 100., false), (None, 0., 40., true), (None, 0., 2., false), (None, 60., 0., true)] {
        let mut factors = Vec::new();
        for level in ["", "heart-chambers", "left-ventricle-wall"] {
            let mut rt = desktop();
            if level.is_empty() {
                atlas_open_part(&mut rt.state, part(5, "left ventricle"), None, true);
            } else {
                zoom::open_named(&mut rt.state, "heart", level);
            }
            rt.state.body.zoom.dive = None;
            settle(&mut rt);
            rt.pointer_move(760., 250.);
            let (half, zoomed, pan) = (rt.state.body.half, rt.state.body.zoom.zoom, [rt.state.body.pan, rt.state.body.zoom.pan]);
            rt.wheel_event(rune::WheelEvent::new(dx, dy).ticks(ticks).precise(precise).at(760., 250.));
            settle(&mut rt);
            let b = &rt.state.body;
            let scene = level == "left-ventricle-wall";
            factors.push(if scene { (zoomed - b.zoom.zoom).exp() } else { half / b.half });
            if factors[0] > 1.01 {
                let moved = if scene { b.zoom.pan != pan[1] } else { b.pan != pan[0] };
                assert!(moved, "{level:?}: towards the pointer");
            }
        }
        assert!(factors.iter().all(|f| (f - factors[0]).abs() < 1e-4), "{ticks:?} {dx} {dy}: {factors:?}");
        assert!(if dy > 0. { factors[0] > 1. } else { factors[0] == 1. });
    }
}

/// STATE-14: reduced motion never starts a camera flight.
#[test]
fn reduced_motion_does_not_fly() {
    zoom::set_calm(true);
    let mut s = AppState::new();
    live(&mut s.body);
    atlas_open_part(&mut s, part(5, "left ventricle"), None, true);
    assert!(s.body.flight.is_none(), "open");
    atlas_up(&mut s);
    assert!(s.body.flight.is_none(), "back");
    atlas_open_classic(&mut s);
    s.body.region(1);
    slice::set(&mut s.body, 2);
    s.body.inspect(vec![part(5, "left ventricle")]);
    s.body.back();
    assert!(s.body.flight.is_none(), "classic");
    zoom::set_calm(false);
}

/// STATE-17: comparing and slicing cannot be on together, and Dissect restores the camera.
#[test]
fn compare_ends_before_another_tool_starts() {
    let mut s = AppState::new();
    atlas_open_classic(&mut s);
    let pose = s.body.pose();
    let start = |s: &mut AppState| {
        compare::toggle(&mut s.body);
        compare::choose(&mut s.body, part(5, "left ventricle"));
        assert!(s.body.compare_mode && s.body.pose() != pose);
    };
    start(&mut s);
    slice::set(&mut s.body, 2);
    assert!(!s.body.compare_mode && s.body.plane != 0);
    slice::set(&mut s.body, 0);
    assert_eq!(s.body.pose(), pose);
    start(&mut s);
    menu::dissect(&mut s);
    assert!(s.dissect && !s.body.compare_mode);
    assert_eq!(s.body.pose(), pose, "the camera from before the comparison");
}

/// STATE-17: "Whole body" from a ladder leaves nothing of it behind.
#[test]
fn whole_body_from_a_ladder_clears_it() {
    let mut s = AppState::new();
    atlas_open_part(&mut s, part(5, "left ventricle"), None, true);
    zoom::open_at(&mut s, 0, 1);
    atlas_home(&mut s);
    let z = &s.body.zoom;
    assert!(!z.active && z.saved.is_none() && z.applied.is_none() && z.dive.is_none());
    assert_eq!(s.body.plane, 0);
}
