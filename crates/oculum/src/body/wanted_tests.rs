//! A scene that takes its time leaves the open view alone: see `zoom::arrive`.
use super::*;

struct Slow;
impl Slow {
    fn new() -> Self {
        zoom::ARRIVES.set(Some(false));
        Self
    }
    fn here(&self) {
        zoom::ARRIVES.set(Some(true));
    }
}
impl Drop for Slow {
    fn drop(&mut self) {
        zoom::ARRIVES.set(None);
    }
}
fn runtime() -> rune::Runtime<AppState> {
    let mut rt = rune::Runtime::new(AppState::new(), crate::view, (1280., 800.), rune::Env::new(true, 1.));
    rt.frame(1. / 60.);
    rt.settle_all();
    rt.update(|s, _| s.body.flight = None);
    rt
}
fn look_in(rt: &mut rune::Runtime<AppState>) {
    rt.update(|s, tx| {
        poll(&mut s.body, 1., tx, false);
        zoom::arrive(s, tx);
    });
    rt.frame(1. / 60.);
}
fn knee() -> usize {
    zoom::chain_index("knee-surgery").unwrap()
}

#[test]
fn the_open_body_stays_alive_while_a_guide_is_made_ready() {
    let (slow, mut rt) = (Slow::new(), runtime());
    rt.update(|s, _| zoom::jump(s, knee(), 0));
    look_in(&mut rt);
    assert!(!rt.state.body.zoom.active, "the body is still the open view");
    // It turns, takes no view of the page for that, and zooms.
    let before = (rt.state.body.angles, rt.state.body.half);
    rt.pointer_down(640., 330.);
    for i in 1..20 {
        rt.pointer_move(640. + 6. * i as f32, 330.);
        rt.frame(1. / 60.);
        assert!(steer::free(&rt.state), "movement {i} goes straight to the worker");
    }
    rt.pointer_up(754., 330.);
    look_in(&mut rt);
    assert_ne!(rt.state.body.angles, before.0);
    assert!(rt.state.body.wanted.is_some(), "a turn does not take the guide back");
    // The scene is there: now it opens, and Back leads to where it was asked for.
    slow.here();
    look_in(&mut rt);
    let z = &rt.state.body.zoom;
    assert!(z.active && z.chain == knee() && rt.state.body.wanted.is_none());
}

#[test]
fn going_somewhere_else_takes_a_guide_back_at_once() {
    let (slow, mut rt) = (Slow::new(), runtime());
    rt.update(|s, _| zoom::jump(s, knee(), 0));
    look_in(&mut rt);
    rt.update(|s, _| atlas_open_system(s, 1));
    look_in(&mut rt);
    assert_eq!(rt.state.body.wanted, None);
    slow.here();
    look_in(&mut rt);
    assert!(!rt.state.body.zoom.active, "it does not come after all");
    assert_eq!(rt.state.body.atlas_system, Some(1));
    // Another scene replaces the one that was asked for.
    zoom::ARRIVES.set(Some(false));
    rt.update(|s, _| zoom::jump(s, knee(), 0));
    let heart = zoom::chain_index("heart").unwrap();
    rt.update(move |s, _| zoom::open_at(s, heart, 0));
    slow.here();
    look_in(&mut rt);
    assert!(rt.state.body.zoom.active && rt.state.body.zoom.chain == heart);
}

/// A system whose models are missing: the body that is shown stays until they are here.
#[test]
fn a_system_without_models_leaves_the_open_one_alone() {
    let (slow, mut rt) = (Slow::new(), runtime());
    rt.update(|s, _| atlas_go_system(s, 1));
    look_in(&mut rt);
    assert_eq!(rt.state.body.atlas_system, None);
    let before = rt.state.body.angles;
    rt.pointer_down(640., 330.);
    for x in [660., 700.] {
        rt.pointer_move(x, 330.);
        rt.frame(1. / 60.);
    }
    rt.pointer_up(700., 330.);
    assert_ne!(rt.state.body.angles, before, "it still turns");
    // The reader changes their mind: only the last one opens.
    rt.update(|s, _| atlas_go_system(s, 4));
    slow.here();
    look_in(&mut rt);
    assert_eq!((rt.state.body.atlas_system, rt.state.body.wanted), (Some(4), None));
}

/// The browser compiles in the process that draws the page. A constructor that waits stops all of it.
#[test]
fn no_pipeline_is_made_while_anything_waits_for_it() {
    let crates = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut open = vec![crates.join("oculum/src"), crates.join("oculum-scene/src"), crates.join("oculum-stage/src")];
    let mut seen = 0;
    while let Some(at) = open.pop() {
        for entry in std::fs::read_dir(at).unwrap().map(|e| e.unwrap().path()) {
            if entry.is_dir() {
                open.push(entry);
            } else if entry.extension().is_some_and(|e| e == "rs") && !entry.ends_with("wanted_tests.rs") {
                let text = std::fs::read_to_string(&entry).unwrap();
                let lines: Vec<&str> = text.lines().collect();
                seen += lines.iter().filter(|l| l.contains("_pipeline_async(")).count();
                for (i, _) in lines.iter().enumerate().filter(|(_, l)| ["create_render_pipeline(", "create_compute_pipeline("].iter().any(|c| l.contains(c))) {
                    let before = &lines[i.saturating_sub(8)..i];
                    // Natively, or when the browser has it compiled already.
                    let native = before.iter().any(|l| l.contains("cfg(not(target_arch = \"wasm32\"))") || l.contains("web::precompile("));
                    assert!(native, "{}:{}: a pipeline that the browser would wait for", entry.display(), i + 1);
                }
            }
        }
    }
    assert!(seen >= 2, "the constructors are still found by name");
}
