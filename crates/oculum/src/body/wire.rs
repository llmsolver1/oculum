//! Messages between the page and the render worker. The page says what the stage shows, and
//! says it again when that changes. Everything else is the worker's own business: time, size,
//! samples, and moving the last picture to a new camera until the next is ready.
//!
//! On the wire a message is an array: the enum as JSON, then its large parts (the canvas, part
//! colours, ids) as transferred objects.
#![cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
use super::{
    jobs::{Id, Slot},
    phases::Cycle,
    plan::Clock,
};
use serde::{Deserialize, Serialize};
use std::rc::Rc;

/// Page to worker.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) enum ToWorker {
    /// The two canvases behind the interface follow: for live pictures, and above it for film.
    /// Sent once, before anything is shown.
    /// The two canvases follow. `edges`: several samples at the edges of structures.
    /// `cpu`: there is no GPU that works, so do not ask for one.
    Canvas {
        edges: bool,
        #[serde(default)]
        cpu: bool,
    },
    /// A scene shader, sent once per worker. Views name it by `key`.
    Shader { key: u32, source: String },
    /// A mesh guide: the URL of its scene and its script (JSON). Sent once per worker.
    Guide { key: u32, scene: String, script: String },
    /// What the atlas views after it show, sent before the first of them. The colours are beside it.
    Choice(Whole),
    /// The stage shows this from now on.
    Show(Box<Show>),
    /// The stage is not visible.
    Hide,
    Job { id: Id, slot: Slot, work: Work },
    /// Forget every job older than `before`.
    Cancel { before: Id },
    /// The mesh packs the open view needs.
    Packs { mask: u64, home: bool, handheld: bool },
    RetryPacks,
    /// The reader wants a performance report.
    Report,
}

/// Work beside the stage, done when the stage needs nothing.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) enum Work {
    /// Get a scene shader or a guide ready before it is opened.
    /// `step`: the one a guide opens with.
    /// `from`: the step that is left for it.
    Warm { key: u32, from: Option<usize>, step: usize, handheld: bool },
}

/// What the stage shows.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Show {
    pub id: Id,
    pub scene: Scene,
    /// Stage in device pixels.
    pub size: [u32; 2],
    pub handheld: bool,
    /// Points of the page that it covers.
    pub points: [u32; 2],
    pub detail: Detail,
    /// The reader moves the view.
    pub hand: bool,
    pub clock: Clock,
    /// The motion repeats.
    pub cycle: Option<Cycle>,
    /// The moment to stand still at on a device that cannot show the motion.
    pub still: Option<f64>,
    /// The reader wants it drawn in 3D although the GPU is only simulated.
    pub slow: bool,
    /// The interface is moving, so leave it more of the GPU.
    pub busy: bool,
    /// Return where the labelled structures are.
    pub labels: bool,
    /// No fades.
    pub calm: bool,
    /// The computer runs on its battery, or the reader looks at another window: a body that only
    /// breathes gets fewer pictures.
    pub thrift: bool,
    /// What it is a view of. A picture of something else fades in.
    pub subject: u64,
    /// The scene itself leads over from the last subject, so nothing fades.
    pub joins: bool,
    /// Pictures with the same number share one coordinate system: one can stand in for the
    /// other from a new camera.
    pub space: Option<u32>,
    /// Pictures made at build time that can stand in.
    pub film: Option<super::film::Look>,
}

/// One variant per renderer. The queue, slicing, timing and the stage are shared.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) enum Scene {
    /// Rasterised atlas meshes. Size, time and jitter are filled in by the worker.
    Body(Box<BodyJob>),
    /// A ray-marched explore scene. Time, size and quality are filled in by the worker.
    March { shader: u32, params: Params },
    /// A mesh guide. The worker has the scene and the script.
    Guide { guide: u32, pose: Pose },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct BodyJob {
    /// Delivered frame size in pixels.
    pub width: u32,
    pub height: u32,
    /// Supersampling per axis: shade at `width*scale x height*scale`, then box-filter each
    /// delivered pixel's footprint in linear light. `1.0` shades at the delivered size.
    pub scale: f32,
    /// Size of the grid of structure ids for picking and labels, if there is one.
    pub ids: Option<[u32; 2]>,
    /// Cinematic finish: vignette strength (0 for print and diagram styles).
    pub vignette: f32,
    pub contrast: [f32; 4],
    /// Sub-LSB dither against banding in the studio gradient (off for flat styles).
    pub dither: bool,
    /// Film grain in the delivered frame (organ close-ups), 0 for none.
    pub grain: f32,
    pub view: [f32; 24],
    /// Named by its version; it travels before (`ToWorker::Choice`).
    #[serde(with = "by_version")]
    pub choice: Rc<Choice>,
}

/// What the atlas shows, whatever it is seen from (`body::choice`). It never changes: another
/// selection has another version.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(crate) struct Choice {
    pub version: u32,
    /// The left leg swings through its walking cycle.
    pub walk: bool,
    pub mask: u64,
    /// The body layers that are visible.
    pub layers: u32,
    /// Organ close-up look: surround tint (linear RGB) and strength (0 = studio).
    pub mood: [f32; 4],
    pub dimmed: Vec<usize>,
    /// Per part: 0 hidden, bit 31 non-pickable regional context, bits 24..30 pose segment, low
    /// 24 bits RGB; then as many opacities. Travels beside the JSON.
    #[serde(skip)]
    pub colors: Vec<u32>,
}
impl PartialEq for Choice {
    fn eq(&self, other: &Self) -> bool {
        self.version == other.version
    }
}
impl Choice {
    /// The open organ is the heart, shown close up.
    pub fn beats(&self) -> bool {
        let shown = |i: &usize| self.colors[i + 1] != 0 && self.colors[i + 1] & 0x8000_0000 == 0;
        self.mood[3] >= 0.99 && super::material::group("heart:ventricles").iter().any(shown)
    }
    /// The same in everything but the number.
    pub fn same(&self, other: &Self) -> bool {
        (self.walk, self.mask, self.layers, &self.dimmed, &self.colors) == (other.walk, other.mask, other.layers, &other.dimmed, &other.colors)
            && self.mood.map(f32::to_bits) == other.mood.map(f32::to_bits)
    }
}
/// A choice that travels itself, not only its number.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Whole(pub Rc<Choice>);
impl Serialize for Whole {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        Choice::serialize(&self.0, s)
    }
}
impl<'de> Deserialize<'de> for Whole {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Choice::deserialize(d).map(|c| Self(Rc::new(c)))
    }
}
mod by_version {
    use super::*;
    pub fn serialize<S: serde::Serializer>(choice: &Rc<Choice>, s: S) -> Result<S::Ok, S::Error> {
        choice.version.serialize(s)
    }
    pub fn deserialize<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Rc<Choice>, D::Error> {
        Ok(Rc::new(Choice { version: u32::deserialize(d)?, ..Default::default() }))
    }
}

/// What the running worker has been given. A new worker has nothing.
#[derive(Default)]
pub(crate) struct Given {
    /// Shaders and guides, by key.
    kits: Vec<u32>,
    choice: Option<u32>,
}
impl Given {
    pub const fn new() -> Self {
        Self { kits: Vec::new(), choice: None }
    }
    /// Whether it has to be sent now.
    pub fn kit(&mut self, key: u32) -> bool {
        let new = !self.kits.contains(&key);
        if new {
            self.kits.push(key);
        }
        new
    }
    pub fn choice(&mut self, version: u32) -> bool {
        self.choice.replace(version) != Some(version)
    }
}

impl BodyJob {
    /// The open organ is the heart, shown close up: the only thing that moves is its beat.
    #[cfg(target_arch = "wasm32")]
    pub(crate) fn heart(&self) -> Option<&'static super::material::View> {
        self.choice.beats().then(|| super::material::view("heart")).flatten()
    }
}

pub(crate) use oculum_stage::{detail::Detail, guide::Pose, report::{Facts, Past}, reproject::Params};

/// Worker to page.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) enum FromWorker {
    /// The module is loaded; jobs may be sent.
    Ready,
    Adapter { label: String, software: bool },
    /// There is a GPU, but it does not work. The CPU draws from now on.
    Fell,
    Packs(Packs),
    /// The worker is busy but not stuck.
    Alive,
    /// The first picture of this worker is on the screen, so whatever stood in for it can go.
    Painted,
    /// What the worker is doing for view `id`, which has no picture yet.
    Working {
        id: Id,
        phase: Phase,
        #[serde(default)]
        part: Option<Part>,
    },
    /// The steps of a guide, a bit for each, that can follow step `from` at once.
    Steps { key: u32, from: usize, ready: u64 },
    /// The same for a view that is made ready while another one is shown.
    Warming { phase: Phase, part: Option<Part> },
    /// A picture of view `id` is on the stage. Sent for the first one, and when structures
    /// have moved. A grid of ids may follow.
    Shown { id: Id, news: News },
    /// What the stage shows from the next display frame on. Names on the picture go by this alone.
    Stage(Stage),
    /// View `id` needs a GPU, and there is only a simulated one. The reader decides.
    Slow { id: Id },
    /// View `id` cannot be drawn. `fatal`: the renderer itself is broken, not just this view.
    Failed { id: Id, message: String, fatal: bool },
    /// The detail that suits the device, when that has changed.
    Suits(Detail),
    Report(Box<Facts>),
    /// Job `id` has ended. Sent exactly once per job. The pixels of a preview may follow.
    Done { id: Id, outcome: Outcome },
}

/// The picture on the stage. It can be older than the clock, and it is moved to a newer camera only
/// as far as it bears, so neither the clock nor the camera of the page say where things are in it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Stage {
    /// The view it was shown for.
    pub id: Id,
    /// Its moment on the view's clock. Between two pictures of a loop, the time between them.
    pub t: f64,
    /// `Motion::breathing` of an atlas picture: 0 nothing moves, 1 it lives, 2 a loop.
    pub moves: u8,
    /// From the scene to the stage (-1..1), as the picture lies there now.
    pub eye: [[f32; 4]; 4],
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Packs {
    pub resident: u64,
    pub generation: u64,
    pub failed: u64,
    pub view: u64,
    /// Share of the view's geometry that has arrived, while some is missing.
    pub progress: Option<f32>,
    pub loading: bool,
    pub downloading: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) enum Phase {
    /// Waiting for the GPU device or a pipeline. No share is known.
    Preparing,
    /// The share of the guide's model that has arrived.
    Loading(f32),
    /// The share of the picture that is finished.
    Drawing(f32),
}

impl Stage {
    /// The moment of a picture, or between it and the `next` one of a loop, of which `share` shows.
    pub fn moment(t: f64, next: Option<(f64, f32)>, period: f64) -> f64 {
        next.map_or(t, |(next, share)| t + (next - t).rem_euclid(period) * f64::from(share))
    }
}

/// How far the worker is, where [`Phase`] does not say it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) enum Part {
    /// Share, and the size of the file in bytes.
    Download(f32, u32),
    Upload(f32),
    /// Finished and all. 0 of 0 when the renderer cannot count them.
    Shaders(u32, u32),
}

/// What the page learns from a picture on the stage.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct News {
    /// Seconds on the view's clock.
    pub t: f64,
    /// Size of the id grid that follows.
    pub ids: Option<[u32; 2]>,
    pub anchors: Option<Vec<Seen>>,
    /// Pixels and samples per pixel, for diagnostics.
    pub pixels: f32,
    /// It is as sharp as this view gets while it moves. The first one of a view need not be.
    pub sharp: bool,
    pub samples: u32,
    /// GPU time, unless it included a first use of a pipeline.
    pub gpu_ms: Option<f32>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) enum Outcome {
    /// Replaced by a newer job or cancelled.
    Dropped,
    Warm,
    Failed(String),
}

/// A structure, a material, or a label of a guide step, that is visible in a picture.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Seen {
    pub id: u32,
    /// Position in the picture, 0 to 1.
    pub at: [f32; 2],
    /// The same point in the scene.
    pub point: [f32; 3],
    /// Grid cells it covers.
    pub area: u32,
}

/// Finds one point per id in a grid of (position, id). `before`: what the last picture of the same
/// subject gave. A point stays the same as long as its place on the surface can be seen, so that a
/// label hangs on the structure and does not wander over it. A new point is the visible cell
/// nearest to the middle of the visible area, away from its edge.
///
/// Positions in the atlas are those at rest (`living`): the page moves them to the moment it shows. Points of another subject or figure do not count:
/// `before` is empty then.
pub(crate) fn seen(cells: &[([f32; 3], f32)], [w, h]: [u32; 2], before: &[Seen]) -> Vec<Seen> {
    let count = (w * h) as usize;
    let cells = &cells[..cells.len().min(count)];
    let id_of = |i: usize| {
        let (point, id) = cells[i];
        (id >= 0.5 && point.iter().all(|v| v.is_finite())).then(|| id.round() as u32)
    };
    let away = |a: [f32; 3], b: [f32; 3]| (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f32>();
    struct Found {
        area: u32,
        sum: [f32; 2],
        old: Option<[f32; 3]>,
        /// The cells nearest to the old point and to the middle: squared distance, index.
        near: (f32, usize),
        best: (f32, usize),
    }
    let mut found: std::collections::BTreeMap<u32, Found> = Default::default();
    for i in 0..cells.len() {
        let Some(id) = id_of(i) else { continue };
        let f = found.entry(id).or_insert_with(|| Found {
            area: 0,
            sum: [0.; 2],
            old: before.iter().find(|s| s.id == id).map(|s| s.point),
            near: (f32::MAX, i),
            best: (f32::MAX, i),
        });
        f.area += 1;
        f.sum[0] += (i as u32 % w) as f32;
        f.sum[1] += (i as u32 / w) as f32;
        if let Some(old) = f.old {
            let d = away(cells[i].0, old);
            if d < f.near.0 {
                f.near = (d, i);
            }
        }
    }
    // The cells beside `i` that show the same.
    let beside = |i: usize, id: u32| {
        let (x, y) = (i as u32 % w, i as u32 / w);
        [(x > 0, 1, false), (x + 1 < w, 1, true), (y > 0, w as usize, false), (y + 1 < h, w as usize, true)]
            .into_iter()
            .filter(|n| n.0)
            .map(move |(_, step, up)| if up { i + step } else { i - step })
            .filter(move |&n| n < cells.len() && id_of(n) == Some(id))
    };
    for i in 0..cells.len() {
        let Some(id) = id_of(i) else { continue };
        let Some(f) = found.get_mut(&id) else { continue };
        let [x, y] = [(i as u32 % w) as f32, (i as u32 / w) as f32];
        let middle = f.sum.map(|v| v / f.area as f32);
        let edge = if beside(i, id).count() < 4 { 1e6 } else { 0. };
        let d = (x - middle[0]).powi(2) + (y - middle[1]).powi(2) + edge;
        if d < f.best.0 {
            f.best = (d, i);
        }
    }
    found
        .into_iter()
        .map(|(id, f)| {
            // Still visible: between its nearest cell and the ones beside that.
            let kept = f.old.filter(|_| {
                let (d, i) = f.near;
                let cell = beside(i, id).map(|n| away(cells[n].0, cells[i].0)).fold(0., f32::max);
                d <= cell * 1.5
            });
            let i = if kept.is_some() { f.near.1 } else { f.best.1 };
            Seen {
                id,
                at: [((i as u32 % w) as f32 + 0.5) / w as f32, ((i as u32 / w) as f32 + 0.5) / h as f32],
                point: kept.unwrap_or(cells[i].0),
                area: f.area,
            }
        })
        .collect()
}

#[cfg(target_arch = "wasm32")]
pub(crate) use transport::{Parts, packet, unpack};

#[cfg(target_arch = "wasm32")]
mod transport {
    use super::*;
    use js_sys::Array;
    use wasm_bindgen::JsValue;

    /// The objects beside the JSON, in order.
    pub(crate) type Parts = std::collections::VecDeque<JsValue>;

    /// The message and the list of objects to transfer with it.
    pub(crate) fn packet(message: &impl Serialize, parts: &[JsValue]) -> (Array, Array) {
        let json = serde_json::to_string(message).unwrap_or_default();
        let body = Array::of1(&json.into());
        let moved = Array::new();
        for part in parts {
            body.push(part);
            moved.push(part);
        }
        (body, moved)
    }

    pub(crate) fn unpack<T: for<'a> Deserialize<'a>>(data: &JsValue) -> Option<(T, Parts)> {
        if !Array::is_array(data) {
            return None;
        }
        let mut parts: Parts = Array::from(data).iter().collect();
        let json = parts.pop_front()?.as_string()?;
        Some((serde_json::from_str(&json).ok()?, parts))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_survive_the_wire_exactly() {
        let mut params = [[0.1f32; 4]; 16];
        params[3][2] = f32::MIN_POSITIVE;
        params[4][0] = -1.0 / 3.0;
        let show = Show {
            id: u32::MAX,
            scene: Scene::March { shader: 3, params },
            size: [900, 620],
            handheld: true,
            points: [450, 310],
            detail: Detail::default(),
            hand: false,
            clock: Clock { t: 0.1, at: 1.8e12 + 0.25, playing: true, end: Some(9.) },
            cycle: Some(Cycle { period: 0.8, rate: 30. }),
            still: None,
            slow: false,
            busy: false,
            labels: true,
            calm: false,
            thrift: false,
            subject: u64::MAX,
            joins: false,
            space: Some(4),
            film: Some(super::super::film::Look { set: "a/manifest.json".into(), step: "b".into(), yaw: 30., pitch: 0., at: [0.5; 2], height: 1., next: vec![] }),
        };
        let choice = Rc::new(Choice { version: 9, walk: true, mask: u64::MAX - 5, layers: 3, mood: [0.1; 4], dimmed: vec![4], colors: vec![] });
        let ToWorker::Choice(back) = serde_json::from_str(&serde_json::to_string(&ToWorker::Choice(Whole(choice.clone()))).unwrap()).unwrap() else { panic!() };
        assert!(back.0.same(&choice) && back.0 == choice);
        for message in [
            ToWorker::Cancel { before: 7 },
            ToWorker::Packs { mask: u64::MAX - 1, home: true, handheld: false },
            ToWorker::Show(Box::new(show)),
        ] {
            let json = serde_json::to_string(&message).unwrap();
            assert_eq!(serde_json::from_str::<ToWorker>(&json).unwrap(), message);
        }
        let news = News { anchors: Some(vec![Seen { id: 4, at: [0.25, 0.5], point: [1e-7, 2., -3.], area: 9 }]), t: 1. / 3., ..Default::default() };
        let shown = FromWorker::Shown { id: 1, news };
        assert_eq!(serde_json::from_str::<FromWorker>(&serde_json::to_string(&shown).unwrap()).unwrap(), shown);
    }

    /// A turn sends the camera and the number of the choice, never the choice itself.
    #[test]
    fn a_movement_is_a_small_message() {
        let choice = Rc::new(Choice { version: 77, dimmed: (0..6000).collect(), colors: vec![9; 12_000], ..Default::default() });
        let job = BodyJob {
            width: 0, height: 0, scale: 1., ids: Some([320, 200]), vignette: 0.15, contrast: [1280., 800., 260., 1280.],
            dither: true, grain: 0., view: std::array::from_fn(|i| i as f32 * 0.123_456_7), choice,
        };
        let show = Show {
            id: 123_456, scene: Scene::Body(Box::new(job)), size: [2560, 1600], handheld: false, points: [1280, 800],
            detail: Detail::default(), hand: true, clock: Clock { t: 123.456_789, at: 1.8e12 + 0.123, playing: true, end: None },
            cycle: Some(Cycle { period: 4.2, rate: 6. }), still: Some(0.), slow: false, busy: false, labels: true, calm: false, thrift: false,
            subject: u64::MAX, joins: false, space: Some(0),
            film: Some(super::super::film::Look { set: "packs/atlas/film/manifest.json".into(), step: "home-female".into(), yaw: 31.234_567, pitch: 12.345_678, at: [0.5; 2], height: 1., next: vec![] }),
        };
        let message = ToWorker::Show(Box::new(show));
        let json = serde_json::to_string(&message).unwrap();
        assert!(json.len() < 1500, "{} bytes for one movement", json.len());
        let back: ToWorker = serde_json::from_str(&json).unwrap();
        assert!(back == message);
        let ToWorker::Show(show) = back else { panic!() };
        let Scene::Body(job) = show.scene else { panic!() };
        assert!(job.choice.version == 77 && job.choice.colors.is_empty() && job.choice.dimmed.is_empty(), "only its number travels");
    }

    /// The worker gets everything once, and a new one gets everything again.
    #[test]
    fn a_new_worker_is_given_everything_again() {
        let mut given = Given::new();
        assert!(given.choice(3) && !given.choice(3) && given.kit(8) && !given.kit(8));
        assert!(given.choice(4) && given.choice(3), "it keeps only the last choice");
        given = Given::new();
        assert!(given.choice(3) && given.kit(8));
    }

    /// The reader's pan and the fit to the stage move and scale the picture as announced.
    #[test]
    fn a_guide_camera_follows_pan_zoom_and_stage_shape() {
        use oculum_scene::Camera;
        let script = Camera::default();
        let aspect = 1.6;
        let see = |p: Pose, point: [f32; 3]| crate::body::zoom::guide::place(&p.camera(script), point, aspect).unwrap();
        let still = Pose { fit: 1., ..Default::default() };
        let near = |a: [f32; 2], b: [f32; 2]| (0..2).all(|i| (a[i] - b[i]).abs() < 1e-3);
        assert!(near(see(still, [0.; 3]), [0.5, 0.5]));
        let top = see(still, [0., 60., 0.])[1];
        assert!(near(see(Pose { pan: [0.32, 0.1], ..still }, [0.; 3]), [0.5 + 0.32 / aspect, 0.6]));
        // A narrow stage shows more above and below; the subject keeps its size.
        let tall = see(Pose { fit: 2., ..still }, [0., 60., 0.])[1];
        assert!(((0.5 - tall) * 2. - (0.5 - top)).abs() < 1e-4);
        let close = see(Pose { orbit: [0., 0., -(2f32.ln())], ..still }, [0., 60., 0.])[1];
        assert!((0.5 - close) > (0.5 - top) * 1.9);
        // Dragging to the right turns the front of the subject to the right.
        let turned = see(Pose { orbit: [-0.3, 0., 0.], ..still }, [0., 0., 60.])[0];
        assert!(turned > 0.5, "{turned}");
    }

    #[test]
    fn a_probe_reports_a_visible_cell_of_each_material() {
        // A ring of material 7 around material 2, one stray cell without a hit.
        let (w, h) = (9u32, 9u32);
        let mut cells = Vec::new();
        for y in 0..h {
            for x in 0..w {
                let r = (x as i32 - 4).abs().max((y as i32 - 4).abs());
                let id = match r { 0 | 1 => 2., 2 => 0., 3 => 7., _ => 0. };
                cells.push(([x as f32, y as f32, 1.], id));
            }
        }
        let found = seen(&cells, [w, h], &[]);
        assert_eq!(found.iter().map(|s| (s.id, s.area)).collect::<Vec<_>>(), [(2, 9), (7, 24)]);
        assert_eq!(found[0].point, [4., 4., 1.]);
        let [x, y, _] = found[1].point;
        assert_eq!((x as i32 - 4).abs().max((y as i32 - 4).abs()), 3, "on the ring, not in its hole");
        assert!(seen(&[([f32::NAN; 3], 3.)], [1, 1], &[]).is_empty());
    }

    /// A ball seen from the front while it turns: the point stays where it is on the ball until it
    /// goes behind the edge, and only then there is another.
    #[test]
    fn a_point_stays_on_the_surface_while_it_can_be_seen() {
        let size = 61u32;
        let look = |turn: f32| -> Vec<([f32; 3], f32)> {
            (0..size * size)
                .map(|i| {
                    let [x, y] = [(i % size) as f32, (i / size) as f32].map(|v| (v + 0.5) / size as f32 * 2.2 - 1.1);
                    let r = 1. - x * x - y * y;
                    if r <= 0. {
                        return ([0.; 3], 0.);
                    }
                    // Back into the ball's own coordinates.
                    let (z, (s, c)) = (r.sqrt(), turn.sin_cos());
                    ([c * x - s * z, y, s * x + c * z], 5.)
                })
                .collect()
        };
        let front = seen(&look(0.), [size; 2], &[]);
        assert!(front.len() == 1 && front[0].point[2] > 0.98, "{front:?}");
        let mut last = front.clone();
        for step in 1..=15 {
            last = seen(&look(step as f32 * 5f32.to_radians()), [size; 2], &last);
            assert_eq!(last[0].point, front[0].point, "at {} degrees", step * 5);
        }
        let after = seen(&look(100f32.to_radians()), [size; 2], &last);
        assert_ne!(after[0].point, front[0].point, "it has turned away");
        // Nothing of another subject is kept.
        assert_ne!(seen(&look(1.), [size; 2], &[])[0].point, front[0].point);
    }
}
