use super::*;
use crate::raster::{self, FIELD_N};
use oculum_vision::{ScenarioFrameOptions, binocular_metrics, field_metrics, frame_for_scenario};
use rune::Pixels;
use std::rc::Rc;

#[derive(Clone, Copy, PartialEq)]
struct Model {
    scenario: ScenarioId,
    t: f64,
    aura: AuraMode,
    side: Side,
    affected: MonocularEye,
}

#[derive(Clone, Copy, PartialEq)]
struct Key {
    model: Model,
    eye: Eye,
    fov: i32,
    /// Real seconds of shimmer. The maps and metrics always show it still.
    shimmer: f64,
}

impl Key {
    fn current(s: &AppState) -> Self {
        Self {
            model: Model {
                scenario: s.scenario_id,
                t: s.scenario_t,
                aura: s.aura_mode,
                side: s.aura_side,
                affected: s.scenario_eye,
            },
            eye: s.eye,
            fov: s.scene_fov,
            shimmer: s.shimmer_clock,
        }
    }

    // Pure computation: the worker never constructs AppState or any Rune resources.
    fn compute(self, need_maps: bool) -> (Vec<u8>, Option<Maps<Vec<u8>>>) {
        let m = self.model;
        let f = frame_for_scenario(
            m.scenario,
            m.t,
            &ScenarioFrameOptions {
                aura_mode: m.aura,
                side: m.side,
                eye: Some(m.affected),
            },
        );
        let f = f.with_shimmer(self.shimmer);
        let field = raster::render_scene_field(&f.od, &f.os, self.eye, m.t, self.fov.into());
        let f = f.with_shimmer(0.0);
        let maps = need_maps.then(|| Maps {
            od: raster::render_perimetry(&f.od, MonocularEye::OD, m.t),
            os: raster::render_perimetry(&f.os, MonocularEye::OS, m.t),
            metrics: (
                field_metrics(&f.od, m.t),
                field_metrics(&f.os, m.t),
                binocular_metrics(&f.od, &f.os, m.t),
            ),
            caption: f.caption,
            time: f.time_label,
        });
        (field, maps)
    }
}

pub(super) struct Maps<T> {
    pub od: T,
    pub os: T,
    pub metrics: (FieldMetrics, FieldMetrics, FieldMetrics),
    pub caption: String,
    pub time: String,
}

fn pixels(w: usize, h: usize, bytes: Vec<u8>) -> Pixels {
    let px = Pixels::new();
    px.set(w as u32, h as u32, bytes);
    px
}

impl Maps<Vec<u8>> {
    fn upload(self) -> Rc<Maps<Pixels>> {
        Rc::new(Maps {
            od: pixels(2 * PERIM_W, 2 * PERIM_H, self.od),
            os: pixels(2 * PERIM_W, 2 * PERIM_H, self.os),
            metrics: self.metrics,
            caption: self.caption,
            time: self.time,
        })
    }
}

pub(super) struct Frame {
    key: Key,
    sequence: u64,
    pub field: Pixels,
    pub maps: Rc<Maps<Pixels>>,
}

#[derive(Default)]
pub(crate) struct Lab {
    frames: Vec<Frame>,
    sequence: u64,
    pub(super) failed: bool,
    #[cfg(target_arch = "wasm32")]
    client: Option<worker::Client>,
}

impl Lab {
    pub(crate) fn new_sequence(&mut self) {
        self.sequence += 1;
    }

    fn maps(&self, key: Key) -> Option<Rc<Maps<Pixels>>> {
        self.frames
            .iter()
            .find(|f| f.key.model == key.model)
            .map(|f| f.maps.clone())
    }

    fn insert(&mut self, key: Key, sequence: u64, field: Vec<u8>, maps: Rc<Maps<Pixels>>) {
        self.frames.insert(
            0,
            Frame {
                key,
                sequence,
                field: pixels(FIELD_N, FIELD_N, field),
                maps,
            },
        );
        self.frames.truncate(5);
    }

    fn select(&mut self, key: Key) -> bool {
        let Some(i) = self.frames.iter().position(|f| f.key == key) else {
            return false;
        };
        self.frames[..=i].rotate_right(1);
        self.frames[0].sequence = self.sequence;
        true
    }
}

// Check at view construction too: an input can rebuild the view before the next poll.
// Only uninterrupted playback may present a sampled frame behind the live clock.
pub(super) fn visible(s: &AppState) -> Option<&Frame> {
    let key = Key::current(s);
    s.vision.frames.iter().find(|f| f.key == key).or_else(|| {
        s.vision.frames.iter().find(|f| {
            let mut sampled = key;
            sampled.model.t = f.key.model.t;
            sampled.shimmer = f.key.shimmer;
            s.scenario_playing
                && f.sequence == s.vision.sequence
                && sampled == f.key
                && sampled.model.t <= key.model.t
        })
    })
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn refresh_native(s: &mut AppState) {
    let key = Key::current(s);
    let lab = &mut s.vision;
    if !lab.select(key) {
        let shared = lab.maps(key);
        let (field, maps) = key.compute(shared.is_none());
        lab.insert(
            key,
            lab.sequence,
            field,
            shared.or_else(|| maps.map(Maps::upload)).unwrap(),
        );
    }
    s.vision_dirty = false;
}

#[cfg(target_arch = "wasm32")]
mod worker;
#[cfg(target_arch = "wasm32")]
pub(super) use worker::poll;

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    #[test]
    fn capture_ui_switch_and_reuse() {
        let mut s = AppState::new();
        s.body.active = false;
        s.set_mode(Mode::Simulation);
        s.set_mode(Mode::Vision);
        s.set_eye(Eye::OU);
        let mut rt = rune::Runtime::new(s, crate::view, (1440., 960.), rune::Env::new(true, 1.));
        rt.frame(1. / 60.);
        assert!(
            rt.elements()
                .iter()
                .any(|e| e.text.as_deref() == Some("Computing field model…"))
        );
        rt.state.refresh_vision_caches();
        let first = visible(&rt.state).unwrap();
        let maps = first.maps.clone();
        let field = first.field.signature();
        assert_eq!(maps.od.size(), (640, 576));
        rt.frame(1. / 60.);
        rt.click_by_role("button", "OD · right");
        rt.frame(1. / 60.);
        assert_eq!(rt.state.eye, Eye::OD);
        assert!(visible(&rt.state).is_none());
        rt.state.refresh_vision_caches();
        assert!(Rc::ptr_eq(&maps, &visible(&rt.state).unwrap().maps));
        rt.state.set_eye(Eye::OU);
        assert_eq!(visible(&rt.state).unwrap().field.signature(), field);
    }

    #[test]
    fn playback_samples_never_cover_a_seek_or_pause() {
        let mut s = AppState::new();
        s.set_mode(Mode::Vision);
        s.set_scenario(ScenarioId::MigraineAura);
        s.set_scenario_t(s.scenario().time.min);
        s.refresh_vision_caches();
        s.toggle_play();
        s.advance_playback(0.2);
        assert!(visible(&s).is_some());
        s.toggle_play();
        assert!(visible(&s).is_none());
        s.refresh_vision_caches();
        assert_eq!(visible(&s).unwrap().maps.time, s.time_label());
        s.toggle_play();
        s.set_scenario_t(s.scenario().time.max);
        assert!(visible(&s).is_none());
    }
}
