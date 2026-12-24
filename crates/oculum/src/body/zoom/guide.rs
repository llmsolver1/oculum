//! Guides drawn from a mesh scene (`oculum-scene`). The steps of the script are the levels of
//! the chain, matched by key. The page loads the script, because it decides which moment to
//! show; the worker loads the scene.
use super::{Chain, Ladder, Level, atlas, ease};
use crate::body::wire::Pose;
use oculum_scene::{Camera, Script, Step, V3};
use serde::{Deserialize, Serialize};
use std::{cell::RefCell, collections::HashMap, rc::Rc};

/// Files beside the `pack.json` that names them.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::body) struct MeshSceneDef {
    /// The scene, gzip-compressed (`.osc.gz`).
    pub scene: String,
    /// The script (JSON). Its steps have the keys of the chain's levels.
    pub script: String,
    /// Manifest of the pictures that stand in where the scene cannot be drawn (see `film`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub film: Option<String>,
}

/// The same files as URLs.
#[derive(Debug)]
pub(crate) struct Files {
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    pub scene: String,
    pub script: String,
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    pub film: Option<String>,
}
impl Files {
    pub(super) fn new(pack: &str, def: &MeshSceneDef) -> Option<Self> {
        let valid = |s: &str| {
            !s.is_empty() && !s.starts_with('.') && s.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_' | b'.'))
        };
        // A film has a folder of its own.
        let url = |name: &str| (valid(pack) && name.split('/').all(valid)).then(|| format!("packs/{pack}/{name}"));
        let film = match &def.film {
            Some(name) => Some(url(name)?),
            None => None,
        };
        Some(Self { scene: url(&def.scene)?, script: url(&def.script)?, film })
    }
}

enum State {
    #[cfg(target_arch = "wasm32")]
    Loading,
    /// The script, and the key the worker knows the guide by.
    Ready(Rc<Script>, #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))] u32),
    Failed,
}
thread_local! {
    static SCRIPTS: RefCell<HashMap<&'static str, State>> = RefCell::default();
}

/// Reads a script and checks that it has a step for every level.
fn parse(text: &str, levels: &[Level]) -> Result<Script, String> {
    let script = Script::parse(text)?;
    let missing: Vec<_> = levels.iter().map(|l| l.key).filter(|k| script.step(k).is_none()).collect();
    if missing.is_empty() { Ok(script) } else { Err(format!("no step for {}", missing.join(", "))) }
}

fn install(chain: &'static Chain, url: &'static str, text: Option<String>) {
    let state = match text.map(|t| parse(&t, chain.levels).map(|script| (script, t))) {
        Some(Ok((script, _text))) => {
            #[cfg(target_arch = "wasm32")]
            let key = crate::body::link::guide(&chain.mesh.as_ref().map_or("", |m| &m.scene), &_text);
            #[cfg(not(target_arch = "wasm32"))]
            let key = 0;
            State::Ready(Rc::new(script), key)
        }
        Some(Err(_message)) => {
            #[cfg(target_arch = "wasm32")]
            web_sys::console::warn_1(&format!("{url}: {_message}").into());
            State::Failed
        }
        None => State::Failed,
    };
    SCRIPTS.with_borrow_mut(|s| s.insert(url, state));
}

fn load(chain: &'static Chain, url: &'static str) {
    #[cfg(target_arch = "wasm32")]
    {
        SCRIPTS.with_borrow_mut(|s| s.insert(url, State::Loading));
        wasm_bindgen_futures::spawn_local(async move {
            let file = crate::downloads::open(url, crate::downloads::Kind::Raw).await;
            install(chain, url, file.ok().and_then(|f| String::from_utf8(f.bytes).ok()));
            crate::body::link::wake();
        });
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../apps/web").join(url);
        install(chain, url, std::fs::read_to_string(file).ok());
    }
}

/// The chain's script, if it is here.
pub(super) fn script(chain: &Chain) -> Option<Rc<Script>> {
    let url = chain.mesh.as_ref()?.script.as_str();
    SCRIPTS.with_borrow(|s| match s.get(url) {
        Some(State::Ready(script, _)) => Some(script.clone()),
        _ => None,
    })
}
/// Loads the script when it is first asked for. `Ok(false)`: on its way.
pub(super) fn request(chain: &'static Chain) -> Result<bool, ()> {
    let Some(files) = &chain.mesh else { return Err(()) };
    let url = files.script.as_str();
    if !SCRIPTS.with_borrow(|s| s.contains_key(url)) {
        load(chain, url);
    }
    SCRIPTS.with_borrow(|s| match s.get(url) {
        Some(State::Ready(..)) => Ok(true),
        Some(State::Failed) | None => Err(()),
        #[cfg(target_arch = "wasm32")]
        Some(State::Loading) => Ok(false),
    })
}
/// Where the script has the step of this level.
#[cfg(target_arch = "wasm32")]
pub(super) fn step(chain: &Chain, level: usize) -> usize {
    script(chain).and_then(|s| s.step(chain.levels.get(level)?.key)).unwrap_or(0)
}
pub(super) fn retry(chain: &Chain) {
    if let Some(files) = &chain.mesh {
        SCRIPTS.with_borrow_mut(|s| {
            if matches!(s.get(files.script.as_str()), Some(State::Failed)) {
                s.remove(files.script.as_str());
            }
        });
    }
}
/// The key jobs name the guide by.
#[cfg(target_arch = "wasm32")]
pub(super) fn key(chain: &Chain) -> Option<u32> {
    let url = chain.mesh.as_ref()?.script.as_str();
    SCRIPTS.with_borrow(|s| match s.get(url) {
        Some(State::Ready(_, key)) => Some(*key),
        _ => None,
    })
}

/* ---------------------------------- the clock ---------------------------------- */

/// The moment of a step to show. `clock` is the time since the step was entered, or `None`
/// while it has not begun to play. A view without motion shows the moment the text describes.
fn moment(step: &Step, clock: Option<f32>, paused: bool, motion: bool) -> f32 {
    match clock {
        _ if !motion => step.still,
        Some(t) => t,
        None if paused => step.still,
        None => 0.,
    }
}
fn ended(step: &Step, clock: Option<f32>) -> bool {
    step.seconds <= 0. || (step.once && clock.is_some_and(|t| t >= step.seconds))
}

/// How the open step runs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::body) struct Timing {
    pub t: f32,
    /// It plays once and stops here.
    pub end: Option<f32>,
    /// It repeats after this long.
    pub period: Option<f32>,
    /// The moment its text describes.
    pub still: f32,
}

impl Ladder {
    /// Runs `with` on the script's step for `level`, if this is a mesh guide that is loaded.
    fn step_of<T>(&self, level: usize, with: impl FnOnce(&Script, usize) -> T) -> Option<T> {
        let script = script(self.chain())?;
        let index = script.step(self.chain().levels.get(level)?.key)?;
        Some(with(&script, index))
    }
    /// The moment the open step shows.
    pub(super) fn moment(&self) -> f32 {
        self.step_of(self.level, |s, i| moment(&s.steps[i], self.clock, self.paused, !super::calm())).unwrap_or(0.)
    }
    /// The step shows nothing that moves any more: it has played, or it is a still.
    pub(in crate::body) fn ended(&self) -> bool {
        self.step_of(self.level, |s, i| ended(&s.steps[i], self.clock)).unwrap_or(false)
    }
    /// The step plays once, so the controls offer to play it again.
    pub(in crate::body) fn replays(&self) -> bool {
        self.step_of(self.level, |s, i| s.steps[i].once && s.steps[i].seconds > 0.).unwrap_or(false)
    }
    pub(in crate::body) fn replay(&mut self) {
        self.clock = None;
        self.paused = false;
        self.last = 0.;
    }
}

/* ---------------------------------- the picture --------------------------------- */

/// What the worker should draw now.
pub(super) fn pose(z: &Ladder, w: f32, h: f32, offset: f32) -> Option<(Pose, Timing)> {
    let k = z.dive.map_or(1., |d| ease(d.t));
    let mix = |a: f32, b: f32| a + (b - a) * k;
    let (mut orbit, mut pan) = ([z.yaw, z.pitch, z.zoom], z.pan);
    let mut from = None;
    if let Some(d) = z.dive {
        match d.from {
            Some(level) => {
                orbit = [mix(d.yaw, orbit[0]), mix(d.pitch, orbit[1]), mix(d.zoom, orbit[2])];
                pan = [mix(d.pan[0], pan[0]), mix(d.pan[1], pan[1])];
                from = z.step_of(level, |_, i| (i as u32, d.left_at, d.t.clamp(0., 1.)));
            }
            // The guide opens: it comes a little closer.
            None => orbit[2] += 0.12 * (1. - k),
        }
    }
    let [side, shift] = if w < 760. { atlas::mobile_stage(w, h) } else { [h.min(w), 0.] };
    let chosen = z.hover.or(z.part).and_then(|i| z.current().parts.get(i));
    z.step_of(z.level, |script, i| {
        let step = &script.steps[i];
        let highlight = chosen.and_then(|p| step.labels.iter().position(|l| l.key == p.material));
        let pose = Pose {
            step: i as u32,
            t: z.moment(),
            from,
            orbit,
            pan: [(0.5 * offset + pan[0]) * w / h.max(1.), pan[1] - 0.5 * shift],
            fit: h / side.max(1.),
            highlight: highlight.map_or(0, |i| i as u32 + 1),
        };
        let moves = step.seconds > 0.;
        let timing = Timing {
            t: pose.t,
            end: if step.once || !moves { Some(step.seconds) } else { None },
            period: (moves && !step.once).then_some(step.seconds),
            still: step.still,
        };
        (pose, timing)
    })
}

/// The camera of the open step at `t` seconds, while it is not changing to another step.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub(super) fn camera(z: &Ladder, w: f32, h: f32, offset: f32, t: f32) -> Option<Camera> {
    let (pose, _) = pose(z, w, h, offset).filter(|(p, _)| p.from.is_none())?;
    z.step_of(z.level, |script, i| pose.camera(script.steps[i].camera_at(script.local_time(i, t))))
}
/// Where a point of the scene (mm) is in the picture, 0..1.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub(in crate::body) fn place(camera: &Camera, [x, y, z]: [f32; 3], aspect: f32) -> Option<[f32; 2]> {
    let back = (camera.eye - camera.target).unit();
    let right = camera.up.cross(back).unit();
    let d = V3 { x, y, z } - camera.eye;
    let half = -d.dot(back) * (camera.fov.to_radians() * 0.5).tan();
    let at = [0.5 + 0.5 * d.dot(right) / (half * aspect), 0.5 - 0.5 * d.dot(back.cross(right)) / half];
    (half > 1e-3 && at.iter().all(|v| v.is_finite())).then_some(at)
}

/// Material id (see [`super::Part::id`]) of a label of the open step.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub(super) fn material(z: &Ladder, label: u32) -> Option<i32> {
    let key = z.step_of(z.level, |s, i| Some(s.steps[i].labels.get(label.checked_sub(1)? as usize)?.key.clone()))??;
    z.current().parts.iter().find(|p| p.mechanism.is_none() && p.material == key).map(|p| p.id)
}

/// Labels of a picture, one per cell of a small grid: index in the step plus one, or 0.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub(super) struct Grid {
    pub labels: Vec<u16>,
    pub size: [u32; 2],
}
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
impl Grid {
    /// The label at a point of the picture (0..1), or the nearest one within `reach` cells.
    pub(super) fn pick(&self, at: [f32; 2], reach: i32) -> Option<u32> {
        let [w, h] = self.size.map(|v| v as i32);
        let [cx, cy] = [(at[0] * w as f32).floor() as i32, (at[1] * h as f32).floor() as i32];
        let mut best = None;
        for (dx, dy) in (-reach..=reach).flat_map(|y| (-reach..=reach).map(move |x| (x, y))) {
            let (x, y, d) = (cx + dx, cy + dy, dx * dx + dy * dy);
            if x < 0 || y < 0 || x >= w || y >= h || d > reach * reach {
                continue;
            }
            let label = self.labels.get((y * w + x) as usize).copied().unwrap_or(0);
            if label != 0 && best.is_none_or(|(old, _)| d < old) {
                best = Some((d, u32::from(label)));
            }
        }
        best.map(|b| b.1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use oculum_scene::script::Label;

    fn step(seconds: f32, still: f32, once: bool) -> Step {
        Step { seconds, still, once, ..Default::default() }
    }

    #[test]
    fn a_step_starts_when_entered_and_stands_still_without_motion() {
        let s = step(10., 9., true);
        assert_eq!(moment(&s, None, false, true), 0., "entered: it plays from the start");
        assert_eq!(moment(&s, None, true, true), 9., "entered while paused: what the text describes");
        assert_eq!(moment(&s, Some(4.), true, true), 4., "paused on the way");
        assert_eq!(moment(&s, Some(4.), false, false), 9., "reduced motion");
        assert!(!ended(&s, None) && !ended(&s, Some(9.9)) && ended(&s, Some(10.)));
        assert!(!ended(&step(8., 0., false), Some(99.)), "a loop goes on");
        assert!(ended(&step(0., 0., false), None), "a still has nothing to play");
    }

    #[test]
    fn file_names_stay_inside_their_pack() {
        let def = |scene: &str| MeshSceneDef { scene: scene.into(), script: "guide.json".into(), film: Some("film/manifest.json".into()) };
        let files = Files::new("zoom-knee-surgery", &def("knee.osc.gz")).unwrap();
        assert_eq!((files.scene.as_str(), files.script.as_str()), ("packs/zoom-knee-surgery/knee.osc.gz", "packs/zoom-knee-surgery/guide.json"));
        assert_eq!(files.film.as_deref(), Some("packs/zoom-knee-surgery/film/manifest.json"));
        for bad in ["../knee.osc.gz", "a//b.osc.gz", "/a", "", ".hidden", "knee osc"] {
            assert!(Files::new("p", &def(bad)).is_none(), "{bad}");
        }
    }

    #[test]
    fn a_finger_finds_a_thin_structure() {
        let mut labels = vec![0; 20 * 10];
        (0..10).for_each(|y| labels[y * 20 + 12] = 3);
        labels[4 * 20 + 9] = 7;
        let grid = Grid { labels, size: [20, 10] };
        assert_eq!(grid.pick([12.5 / 20., 0.5], 0), Some(3));
        assert_eq!(grid.pick([14.5 / 20., 0.5], 1), None);
        assert_eq!(grid.pick([14.5 / 20., 0.5], 2), Some(3));
        assert_eq!(grid.pick([10.5 / 20., 0.45], 2), Some(7), "the nearer one");
        assert_eq!(grid.pick([-0.2, 2.], 1), None);
    }

    /// A chain of three steps from a script made here, so this does not depend on a pack.
    #[test]
    fn steps_hand_over_their_moment_and_play_from_the_start() {
        let level = |key: &'static str| Level {
            key,
            parts: vec![super::super::Part { name: "Bone", material: "bone", id: 5, mechanism: None, note: "", landmark: None }],
            ..Level::empty()
        };
        let levels: &'static [Level] = vec![level("a"), level("b"), level("c")].leak();
        let script = Script {
            schema: 1,
            scene: "x.osc".into(),
            steps: ["a", "b", "c"]
                .iter()
                .enumerate()
                .map(|(i, key)| Step {
                    key: (*key).into(),
                    labels: vec![Label { key: "skin".into(), parts: vec![] }, Label { key: "bone".into(), parts: vec![] }],
                    ..step(4. + i as f32, 3., i == 1)
                })
                .collect(),
        };
        let text = serde_json::to_string(&script).unwrap();
        assert!(parse(&text, levels).is_ok());
        assert_eq!(parse(&text, &[level("a"), level("d")]).unwrap_err(), "no step for d");
        assert!(parse("{}", levels).is_err());

        let url = "packs/test/guide.json";
        let chain: &'static Chain = Box::leak(Box::new(Chain {
            key: "test",
            guide: true,
            mesh: Some(Files { scene: String::new(), script: url.into(), film: None }),
            levels,
            ..Chain::empty()
        }));
        super::super::set_chain(Some(chain));
        install(chain, url, Some(text));
        let mut z = Ladder { active: true, ..Default::default() };
        assert!(!z.ended() && !z.replays());
        z.clock = Some(2.5);
        z.go(1, true);
        let (p, timing) = pose(&z, 1280., 800., 0.).unwrap();
        assert_eq!((p.step, p.t, p.from), (1, 0., Some((0, 2.5, 0.))), "the change starts where step a stood");
        assert_eq!(timing, Timing { t: 0., end: Some(5.), period: None, still: 3. });
        assert!(camera(&z, 1280., 800., 0., 0.).is_none(), "no labels while the camera changes");
        assert!(z.replays() && !z.ended());
        // Back during the change turns it round, at the same moment of both steps.
        z.clock = Some(0.2);
        z.dive.as_mut().unwrap().t = 0.25;
        z.go(0, true);
        let (p, _) = pose(&z, 1280., 800., 0.).unwrap();
        assert_eq!((p.step, p.t, p.from), (0, 2.5, Some((1, 0.2, 0.75))));
        // A third step chosen early in a change still leaves from the step that is mostly seen.
        z.dive = None;
        z.go(1, true);
        z.dive.as_mut().unwrap().t = 0.3;
        z.go(2, true);
        assert_eq!(pose(&z, 1280., 800., 0.).unwrap().0.from.unwrap().0, 0);
        // Highlight, narrow stage, a finished step and Replay.
        z.dive = None;
        z.go(1, false);
        z.part = Some(0);
        let (p, _) = pose(&z, 1280., 800., -0.1).unwrap();
        assert_eq!((p.highlight, p.from, p.fit), (2, None, 1.));
        assert!((p.pan[0] + 0.08).abs() < 1e-6, "{:?}", p.pan);
        assert_eq!(material(&z, 2), Some(5));
        assert_eq!((material(&z, 1), material(&z, 0), material(&z, 9)), (None, None, None));
        assert!(pose(&z, 390., 844., 0.).unwrap().0.fit > 1.2);
        // What the camera looks at is in the middle of the free part of the stage.
        let seen = place(&camera(&z, 1280., 800., -0.1, 0.).unwrap(), [0.; 3], 1.6).unwrap();
        assert!((seen[0] - 0.45).abs() < 1e-3 && (seen[1] - 0.5).abs() < 1e-3, "{seen:?}");
        z.clock = Some(5.);
        assert!(z.ended());
        z.paused = true;
        z.replay();
        assert!(!z.ended() && !z.paused && pose(&z, 1280., 800., 0.).unwrap().0.t == 0.);
    }

    /// A long step that plays once, with a camera that moves by itself. The reader's turn and zoom
    /// come on top of it, and labels are where the picture shows their structures.
    #[test]
    fn labels_follow_a_camera_that_moves_while_the_reader_turns_it() {
        use oculum_scene::{Scene, script::Shot};
        let levels: &'static [Level] = vec![Level { key: "closure", ..Level::empty() }].leak();
        let at = |x: f32, y: f32, z: f32| V3 { x, y, z };
        let shot = |t, eye, target, fov| Shot { t, eye, target, fov, up: V3::Y };
        let shots = vec![shot(0., at(0., 0., 500.), V3::ZERO, 26.), shot(8., at(300., 80., 200.), at(0., 20., 0.), 24.), shot(17., at(-60., 40., 260.), at(10., 0., 0.), 20.)];
        let camera0 = Camera { eye: at(0., 0., 500.), target: V3::ZERO, fov: 26., up: V3::Y };
        let script = Script {
            schema: 1,
            scene: "x.osc".into(),
            steps: vec![Step { key: "closure".into(), camera: camera0, shots, ..step(17., 16., true) }],
        };
        let url = "packs/test/shots.json";
        let chain: &'static Chain = Box::leak(Box::new(Chain {
            key: "test",
            guide: true,
            mesh: Some(Files { scene: String::new(), script: url.into(), film: None }),
            levels,
            ..Chain::empty()
        }));
        super::super::set_chain(Some(chain));
        install(chain, url, Some(serde_json::to_string(&script).unwrap()));
        let mut z = Ladder { active: true, yaw: 0.6, pitch: -0.2, zoom: -0.15, ..Default::default() };
        let (aspect, point) = (1280. / 800., [25., -10., 12.]);
        let mut seen = Vec::new();
        for t in [0., 3., 8., 12.5, 17., 40.] {
            z.clock = Some(t);
            let (p, timing) = pose(&z, 1280., 800., 0.).unwrap();
            assert_eq!((timing.end, timing.period), (Some(17.), None));
            // What the worker draws.
            let drawn = p.camera(script.frame(&Scene::new(""), 0, p.t, None).camera);
            let label = place(&camera(&z, 1280., 800., 0., t).unwrap(), point, aspect).unwrap();
            assert_eq!(label, place(&drawn, point, aspect).unwrap(), "{t} s");
            seen.push(label);
        }
        assert!((seen[0][0] - seen[2][0]).abs() > 0.01, "the camera moves: {seen:?}");
        assert_eq!(seen[4], seen[5], "it holds its last moment");
        assert!(z.ended() && z.replays());
        z.replay();
        assert!(!z.ended());
        assert_eq!(pose(&z, 1280., 800., 0.).unwrap().1.t, 0.);
        assert_eq!((z.yaw, z.zoom), (0.6, -0.15), "Replay leaves the reader's view");
    }
}
