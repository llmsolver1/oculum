use super::*;
use rune::Runtime;

/// Classic study layout state for tests that exercise the legacy docked workspace (still
/// reachable from More → Classic study workspace).
fn legacy() -> AppState {
    let mut s = AppState::new();
    s.body.overview = false;
    s.body.atlas_system = None;
    s.body.system = 0;
    s.body.subsection = 0;
    s.body.mask = 1;
    s.body.plane = 0;
    s.body.left = true;
    s.body.selected = None;
    s.body.only = None;
    s.body.previous = None;
    s.body.hidden.clear();
    s.body.pivot = [0.0, 0.90, 0.0];
    s.body.half = 1.15;
    s.body.angles = [0.0; 2];
    s.body.pan = [0.0; 2];
    s
}

fn desktop<const W: usize>() -> Runtime<AppState> {
    let mut rt = Runtime::new(
        legacy(),
        |s, cx| view(s, cx, W as f32, 900.),
        (W as f32, 900.),
        rune::Env::new(true, 1.),
    );
    rt.frame(0.);
    rt
}
fn rect(rt: &Runtime<AppState>, key: &str) -> [f32; 4] {
    rt.elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some(key))
        .unwrap_or_else(|| panic!("missing {key}"))
        .rect
}
#[test]
fn system_panel_stays_anchored_across_eye_scales(){
    for (width,height) in [(860.,640.),(1440.,900.)]{
        let mut rt=Runtime::new(legacy(),crate::view,(width,height),rune::Env::new(true,1.));
        rt.frame(0.);
        rt.settle_all();
        rt.frame(0.);
        let bounds=rect(&rt,"systems-panel");
        let search=rect(&rt,"system-search");
        for name in ["Eye","Cells","Whole eye","Skeleton"] {
            rt.click_by_role_in("systems-panel","button",name);
            rt.settle_all();
            rt.frame(0.);
            let panel=rect(&rt,"systems-panel");
            assert_eq!(panel[..3],bounds[..3],"{name} anchor and width at {width}");
            if name=="Skeleton" {
                assert_eq!(panel,bounds);
            } else {
                assert_eq!(panel[1]+panel[3],height-FOOTER_H-8.,"{name} bottom at {width}");
            }
            assert_eq!(rect(&rt,"system-search"),search,"{name} search at {width}");
        }
    }
}

#[test]
fn slice_panel_fits_arteries_and_expands_for_layers() {
    for (width, height) in [(860., 640.), (980., 768.), (1440., 1080.)] {
        let mut rt = Runtime::new(legacy(), crate::view, (width, height), rune::Env::new(true, 1.));
        rt.frame(0.);
        rt.settle_all();
        rt.frame(0.);
        let initial = rect(&rt, "systems-panel");
        rt.click_by_role("button", "Slice view");
        rt.frame(0.);
        rt.click_by_role_in("scene-toolbar", "button", "Arteries");
        rt.settle_all();
        rt.frame(0.);
        let panel = rect(&rt, "systems-panel");
        assert_eq!(panel[..3], initial[..3]);
        let content = rect(&rt, "system-browser");
        assert_eq!(panel[3], (content[3] + 28.).ceil().min(height - 96.), "content fit at {width}");
        assert!(panel[0] + panel[2] <= rect(&rt, "scene-gesture-pill")[0], "hint overlaps at {width}");
        rt.click_by_role_in("systems-panel", "button", "Layers");
        rt.settle_all();
        rt.frame(0.);
        let expanded = rect(&rt, "systems-panel");
        assert!(expanded[3] > panel[3] || panel[3] == height - 96.);
        assert_eq!(expanded[1] + expanded[3], height - 20.);
        assert!(rect(&rt, "system-browser")[3] > expanded[3]);
        rt.click_by_role_in("systems-panel", "button", "Layers");
        rt.settle_all();
        rt.frame(0.);
        assert_eq!(rect(&rt, "systems-panel"), panel);
    }
}

#[test]
fn closing_credits_does_not_move_hint() {
    let mut rt = desktop::<1440>();
    let hint = rect(&rt, "scene-gesture-text");
    let tools = rect(&rt, "scene-tools-anchor");
    for action in [
        "Other",
        "Credits and licences",
        "Close panel",
        "Slice view",
        "3D view",
    ] {
        rt.click_by_role("button", action);
        for _ in 0..24 {
            rt.frame(1. / 60.);
            if rt.state.body.plane == 0 {
                assert_eq!(rect(&rt, "scene-gesture-text"), hint, "{action}");
            }
            assert_eq!(rect(&rt, "scene-tools-anchor"), tools, "{action}");
        }
    }
}
#[test]
fn scene_titles_reserve_space() {
    for mut rt in [
        desktop::<860>(),
        desktop::<1024>(),
        desktop::<1440>(),
        desktop::<1920>(),
    ] {
        for title in [
            "Cavernous sinus overview",
            "Brainstem and cranial nerves",
            "Liver, stomach, pancreas and vessels",
        ] {
            rt.update(|s, tx| {
                s.body.load_system(3);
                s.body.tree.scene = Some(title);
                tx.instant();
            });
            rt.frame(0.);
            let [x, _, w, _] = rect(&rt, "scene-name");
            let [tx, _, tw, _] = rect(&rt, "scene-toolbar");
            assert!(tx + tw <= rt.viewport().0 + 0.1);
            for label in ["Arteries", "Veins", "Nerves", "Add", "Compare"] {
                for e in rt.find_all_by_role_in("scene-toolbar", "button", label) {
                    assert!(e.rect[0] >= x + w + 4., "{title} / {label}: {:?}", e.rect);
                }
            }
        }
    }
}
#[test]
fn add_from_toolbar_preserves_scene_and_is_reversible() {
    let mut rt = desktop::<1440>();
    let original = rt.state.body.visible();
    let position=rect(&rt,"scene-add");
    rt.click_by_role("button", "Add");
    assert!(rt.state.body.adding);
    assert_eq!(rect(&rt,"scene-add"),position);
    for ch in "femur".chars() {
        rt.key(rune::KeyEvent {
            key: Key::Text(ch.to_string()),
            mods: Default::default(),
        });
        rt.frame(0.);
    }
    rt.click_by_role("button", "Add to scene · ligament of head of femur");
    assert!(rt.state.body.adding);
    assert_eq!(rt.state.body.visible().len(), original.len() + 2);
    rt.click_by_role("button", "Remove");
    assert_eq!(rt.state.body.visible(), original);
    rt.click_by_role("button", "Close");
    assert!(!rt.state.body.adding);
    assert_eq!(rect(&rt,"scene-add"),position);
    rt.click_by_role("button", "Compare");
    assert!(rt.state.body.compare_mode);
    assert!(rt.find_all_by_role("button", "Add").is_empty());
}
#[test]
fn pinch_keeps_the_point_under_the_fingers() {
    let mut b = Body::new();
    b.pan = [0.1, -0.2];
    let (w, h, x, y) = (820., 1180., 300., 400.);
    let [sx, sy] = b.shift(w,h);
    let m = [2. * x / w - 1. - sx, 1. - 2. * y / h - sy];
    let before = [(m[0] - b.pan[0]) * b.half, (m[1] - b.pan[1]) * b.half];
    b.zoom_at(1.6, x, y, w, h);
    let after = [(m[0] - b.pan[0]) * b.half, (m[1] - b.pan[1]) * b.half];
    for (a, b) in before.iter().zip(after) {
        assert!((a - b).abs() < 1e-5, "{before:?} {after:?}");
    }
}
#[test]
fn touch_pinch_zooms_and_two_fingers_pan_without_selecting() {
    use rune::TouchPhase::{Ended, Moved, Started};
    // Phone, iPad portrait (phone layout) and iPad landscape (desktop layout).
    for (width, height) in [(390., 844.), (820., 1180.), (1180., 820.)] {
        let mut rt = Runtime::new(
            legacy(),
            crate::view,
            (width, height),
            rune::Env::new(true, 2.),
        );
        rt.frame(0.);
        rt.settle_all();
        rt.frame(0.);
        // Every pixel hits part 0, so a misplaced tap would select it and open its sheet.
        rt.update(|s, tx| {
            s.body.size = [1, 1];
            s.body.ids = vec![1, 0, 0, 0];
            s.body.presented_view=s.body.view_key();
            s.body.selected = None;
            s.body.phone = phone::Sheet::None;
            tx.instant();
        });
        rt.frame(0.);
        let (cx, cy) = (width * 0.5, height * 0.4);
        let mut time = 1.;
        let mut touch = |rt: &mut Runtime<AppState>, id: u64, phase, x: f32, y: f32| {
            time += 0.016;
            rt.touch(id, phase, x, y, time);
            rt.frame(1. / 60.);
        };
        let half = rt.state.body.half;
        touch(&mut rt, 1, Started, cx - 40., cy);
        touch(&mut rt, 1, Moved, cx - 41., cy);
        touch(&mut rt, 2, Started, cx + 40., cy);
        for step in 1..=8 {
            let d = 40. + 10. * step as f32;
            touch(&mut rt, 1, Moved, cx - d, cy);
            touch(&mut rt, 2, Moved, cx + d, cy);
        }
        touch(&mut rt, 2, Ended, cx + 120., cy);
        touch(&mut rt, 1, Ended, cx - 120., cy);
        let b = &rt.state.body;
        assert!(b.half < half * 0.8, "pinch zooms in at {width}: {half} -> {}", b.half);
        assert_eq!(b.selected, None, "the first finger of a pinch is no tap at {width}");
        assert_eq!(phone::current(b), phone::Sheet::None, "no sheet opens during pinch at {width}");
        assert!(!b.dragging, "pinch end restores full quality at {width}");
        let (half, pan, angles) = (b.half, b.pan, b.angles);
        touch(&mut rt, 3, Started, cx - 50., cy);
        touch(&mut rt, 4, Started, cx + 50., cy);
        for step in 1..=6 {
            let d = 12. * step as f32;
            touch(&mut rt, 3, Moved, cx - 50. + d, cy + d / 2.);
            touch(&mut rt, 4, Moved, cx + 50. + d, cy + d / 2.);
        }
        touch(&mut rt, 3, Ended, cx + 22., cy + 36.);
        touch(&mut rt, 4, Ended, cx + 122., cy + 36.);
        let b = &rt.state.body;
        assert!(
            b.pan[0] > pan[0] + 0.05 && b.pan[1] < pan[1] - 0.02,
            "two fingers pan right and down at {width}: {pan:?} -> {:?}",
            b.pan
        );
        assert!((b.half / half - 1.).abs() < 1e-3, "pan keeps zoom at {width}");
        assert_eq!(b.angles, angles, "pan does not rotate at {width}");
        assert_eq!(b.selected, None, "two-finger pan selects nothing at {width}");
        assert_eq!(phone::current(b), phone::Sheet::None, "no sheet opens after pan at {width}");
        assert!(!b.dragging);
        // Starting to rotate with one finger and then adding a second to pinch is still no tap.
        touch(&mut rt, 6, Started, cx, cy);
        touch(&mut rt, 6, Moved, cx + 14., cy);
        touch(&mut rt, 7, Started, cx + 94., cy);
        for step in 1..=5 {
            let d = 10. * step as f32;
            touch(&mut rt, 6, Moved, cx + 14. - d, cy);
            touch(&mut rt, 7, Moved, cx + 94. + d, cy);
        }
        touch(&mut rt, 6, Ended, cx - 36., cy);
        touch(&mut rt, 7, Ended, cx + 144., cy);
        assert_eq!(rt.state.body.selected, None, "drag turned pinch selects nothing at {width}");
        assert_eq!(phone::current(&rt.state.body), phone::Sheet::None);
        assert!(!rt.state.body.dragging);
        // One purposeful finger tap still selects the part under it and opens its sheet.
        touch(&mut rt, 5, Started, cx, cy);
        touch(&mut rt, 5, Ended, cx, cy);
        rt.settle_all();
        rt.frame(1. / 60.);
        let b = &rt.state.body;
        assert_eq!(b.selected, Some(0), "one-finger tap selects at {width}");
        assert_eq!(phone::current(b), phone::Sheet::Detail, "tap opens detail at {width}");
    }
}
#[test]
fn drifted_two_finger_gesture_over_phone_controls_stays_inert() {
    use rune::TouchPhase::{Ended, Moved, Started};
    let (width, height) = (390., 844.);
    let mut rt = Runtime::new(
        legacy(),
        crate::view,
        (width, height),
        rune::Env::new(true, 2.),
    );
    rt.frame(1. / 60.);
    rt.settle_all();
    rt.frame(1. / 60.);
    let button = |rt: &Runtime<AppState>| {
        rt.elements()
            .into_iter()
            .find(|e| !e.inert && e.label.as_deref() == Some("Other"))
            .expect("Other tab")
            .visible
    };
    let [x, y, w, h] = button(&rt);
    let (cx, cy) = (x + w * 0.5, y + h * 0.5);
    let mut time = 1.;
    let mut touch = |rt: &mut Runtime<AppState>, id: u64, phase, x: f32, y: f32| {
        time += 0.016;
        rt.touch(id, phase, x, y, time);
        rt.frame(1. / 60.);
    };
    // The first finger drifts past touch slop before the second lands, all over the same button.
    touch(&mut rt, 1, Started, cx, cy);
    touch(&mut rt, 1, Moved, cx + 12., cy);
    touch(&mut rt, 2, Started, cx - 6., cy);
    touch(&mut rt, 1, Moved, cx + 16., cy);
    touch(&mut rt, 2, Moved, cx - 12., cy);
    touch(&mut rt, 1, Ended, cx + 16., cy);
    touch(&mut rt, 2, Ended, cx - 12., cy);
    rt.settle_all();
    rt.frame(1. / 60.);
    assert_eq!(phone::current(&rt.state.body), phone::Sheet::None);
    // A real single-finger tap still opens the tab.
    touch(&mut rt, 3, Started, cx, cy);
    touch(&mut rt, 3, Ended, cx, cy);
    rt.settle_all();
    rt.frame(1. / 60.);
    assert_eq!(phone::current(&rt.state.body), phone::Sheet::More);
}

#[test]
fn phone_systems_button_is_always_top_left() {
    let systems = |rt: &Runtime<AppState>| {
        rt.find_all_by_role("button", "Systems")
            .into_iter()
            .filter(|e| !e.inert)
            .min_by(|a, b| a.visible[1].total_cmp(&b.visible[1]))
            .unwrap_or_else(|| panic!("missing Systems control"))
            .visible
    };
    for (width, height) in [(320., 568.), (375., 667.), (390., 844.)] {
        let mut rt = Runtime::new(
            legacy(),
            crate::view,
            (width, height),
            rune::Env::new(true, 2.),
        );
        rt.frame(1. / 60.);
        rt.settle_all();
        rt.frame(1. / 60.);
        let [x, y, w, h] = systems(&rt);
        assert!(
            x <= 24. && y < 60. && w >= 44. && h >= 32.,
            "body Systems at {width}: {:?}",
            [x, y, w, h]
        );
    }
    for mode in Mode::ALL {
        let mut rt = Runtime::new(
            legacy(),
            crate::view,
            (375., 667.),
            rune::Env::new(true, 2.),
        );
        rt.frame(1. / 60.);
        rt.update(|s, tx| {
            if mode == Mode::Atlas {
                crate::body::open_eye(s);
            } else {
                s.body.active = false;
                s.set_mode(mode);
            }
            tx.instant();
        });
        rt.settle_all();
        rt.frame(1. / 60.);
        let [x, y, w, h] = systems(&rt);
        assert!(
            x <= 24. && y < 60. && w >= 44. && h >= 32.,
            "{mode:?} Systems: {:?}",
            [x, y, w, h]
        );
    }
}

#[test]
fn phone_eye_workspace_keeps_the_bottom_tab_bar() {
    for (width, height) in [(320., 568.), (375., 667.), (390., 844.)] {
        let mut rt = Runtime::new(
            legacy(),
            crate::view,
            (width, height),
            rune::Env::new(true, 2.),
        );
        rt.frame(1. / 60.);
        rt.settle_all();
        rt.frame(1. / 60.);
        rt.click_by_role("button", "Eye");
        rt.settle_all();
        rt.frame(1. / 60.);
        assert!(!rt.state.body.active, "Eye workspace open at {width}");
        let rows = rt.elements();
        let nav = rows
            .iter()
            .find(|e| e.key.as_deref() == Some("phone-nav"))
            .unwrap_or_else(|| panic!("mobile bottom bar missing on Eye at {width}"));
        assert!(
            (nav.rect[1] + nav.rect[3] - height as f32).abs() < 1.0,
            "bottom bar not anchored at {width}: {:?}",
            nav.rect
        );
        let has = |name: &str| {
            rows.iter().any(|e| {
                e.label.as_deref() == Some(name) || e.text.as_deref() == Some(name)
            })
        };
        for label in ["Explore", "Imaging", "Library", "Other", "Eye"] {
            assert!(has(label), "{label} tab missing on Eye at {width}");
        }
        for label in ["Systems", "Details"] {
            assert!(has(label), "{label} panel control missing on Eye at {width}");
        }
        let warnings = rt.overflow_warnings();
        assert!(warnings.is_empty(), "Eye phone chrome overflow at {width}: {warnings:?}");
        // The Eye panels remain reachable, and Explore returns to the body atlas.
        rt.click_by_role("button", "Systems");
        rt.frame(1. / 60.);
        assert_eq!(rt.state.phone_sheet, 1);
        rt.click_by_role("button", "Systems");
        rt.frame(1. / 60.);
        assert_eq!(rt.state.phone_sheet, 0);
        rt.click_by_role("button", "Explore");
        rt.settle_all();
        rt.frame(1. / 60.);
        assert!(rt.state.body.active);
        assert_eq!(phone::current(&rt.state.body), phone::Sheet::Systems);
    }
}

#[test]
fn eye_and_cells_pinch_zoom_and_two_finger_pan() {
    use rune::TouchPhase::{Ended, Moved, Started};
    let (width, height) = (1180., 820.);
    let mut rt = Runtime::new(legacy(), crate::view, (width, height), rune::Env::new(true, 2.));
    rt.frame(0.);
    rt.settle_all();
    rt.frame(0.);
    let mut time = 1.;
    for name in ["Eye", "Cells"] {
        rt.click_by_role_in("systems-panel", "button", name);
        rt.settle_all();
        rt.frame(0.);
        let host = rect(&rt, "atlas-host");
        let (cx, cy) = (host[0] + host[2] * 0.55, host[1] + host[3] * 0.4);
        let mut touch = |rt: &mut Runtime<AppState>, id: u64, phase, x: f32, y: f32| {
            time += 0.016;
            rt.touch(id, phase, x, y, time);
            rt.frame(1. / 60.);
        };
        let (zoom, selected) = (rt.state.zoom, rt.state.selected);
        touch(&mut rt, 1, Started, cx - 40., cy);
        touch(&mut rt, 2, Started, cx + 40., cy);
        for step in 1..=6 {
            let d = 40. + 10. * step as f32;
            touch(&mut rt, 1, Moved, cx - d, cy);
            touch(&mut rt, 2, Moved, cx + d, cy);
        }
        touch(&mut rt, 1, Ended, cx - 100., cy);
        touch(&mut rt, 2, Ended, cx + 100., cy);
        assert!(rt.state.zoom > zoom * 1.3, "{name} pinch: {zoom} -> {}", rt.state.zoom);
        assert_eq!(rt.state.selected, selected, "{name} pinch is no tap");
        let (zoom, pan) = (rt.state.zoom, rt.state.pan);
        touch(&mut rt, 3, Started, cx - 50., cy);
        touch(&mut rt, 4, Started, cx + 50., cy);
        for step in 1..=6 {
            let d = 12. * step as f32;
            touch(&mut rt, 3, Moved, cx - 50. + d, cy);
            touch(&mut rt, 4, Moved, cx + 50. + d, cy);
        }
        touch(&mut rt, 3, Ended, cx + 22., cy);
        touch(&mut rt, 4, Ended, cx + 122., cy);
        assert!(rt.state.pan != pan, "{name} two-finger pan");
        assert!((rt.state.zoom / zoom - 1.).abs() < 1e-3, "{name} pan keeps zoom");
    }
}
