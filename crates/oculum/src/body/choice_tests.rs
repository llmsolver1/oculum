use super::*;
use crate::work;

fn state() -> AppState {
    let mut s = AppState::new();
    s.body.overview = true;
    s
}
fn part(layer: usize) -> usize {
    catalog().parts.iter().position(|p| p.primary() && p.layer == layer).unwrap()
}

/// What moves only the view leaves the choice alone, and looks at no part.
#[test]
fn a_movement_does_not_touch_the_choice() {
    let mut s = state();
    let first = of(&s.body);
    assert!(!first.colors.is_empty());
    work::take();
    for i in 0..100 {
        let b = &mut s.body;
        b.angles = [i as f32 * 0.03, i as f32 * 0.01];
        b.pan = [i as f32 * 0.002; 2];
        b.half = 0.9 - i as f32 * 0.005;
        b.pivot[1] += 0.001;
        b.hover = Some(i);
        b.anim_t += 0.016;
        b.dragging = i % 2 == 0;
        b.cut = i as f32;
        assert!(Rc::ptr_eq(&of(b), &first));
    }
    assert_eq!(work::take(), [0; 5], "parts, choices, views, frames, moves");
}

/// Everything that should change the picture does. `of` itself checks that nothing is missing
/// from `inputs`, in every test that shows the atlas.
#[test]
fn every_input_makes_a_new_choice() {
    type Change = (&'static str, fn(&mut Body));
    let changes: [Change; 11] = [
        ("system", |b| b.atlas_system = Some(1)),
        ("layers", |b| b.atlas_hidden_layers = 1 << 14),
        ("hidden", |b| b.hidden.push(b.visible()[0])),
        ("open structure", |b| b.only = Some(vec![part(5)])),
        ("open lung", |b| b.only = Some(vec![part(7)])),
        ("highlight", |b| b.spotlight = Some((vec![b.visible()[0]], "x".into()))),
        ("section", |b| (b.only, b.plane) = (Some(vec![part(7)]), 1)),
        ("compare", |b| (b.compare_mode, b.compare, b.selected) = (true, Some(b.visible()[0]), Some(b.visible()[1]))),
        ("opacity", |b| b.opacity[14] = 0.3),
        ("female", |b| b.variant = 1),
        ("workspace", |b| b.overview = false),
    ];
    for (name, change) in changes {
        let mut s = state();
        let before = of(&s.body);
        change(&mut s.body);
        let after = of(&s.body);
        assert_ne!(before.version, after.version, "{name}");
        assert!(!before.same(&after), "{name}");
        // Back again it is made once more, and is what it was.
        assert!(of(&state().body).same(&before), "{name}");
    }
}

/// The opacity of bones counts where bones are visible, and only there.
#[test]
fn the_opacity_of_bones_changes_a_skeleton() {
    let mut s = state();
    s.body.atlas_system = atlas_system_index("skeletal");
    let before = of(&s.body);
    s.body.bone_opacity = 0.3;
    assert!(!of(&s.body).same(&before));
}

/// The same picture reached another way is not sent again.
#[test]
fn an_input_without_effect_keeps_the_version() {
    let mut s = state();
    let before = of(&s.body);
    s.body.system = 3;
    assert!(Rc::ptr_eq(&of(&s.body), &before));
}
