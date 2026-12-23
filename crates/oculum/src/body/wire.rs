//! Messages between the page and the render worker. The page says what the stage shows, and
//! says it again when that changes. Everything else is the worker's own business: time, size,
//! samples, and moving the last picture to a new camera until the next is ready.
//!
//! On the wire a message is an array: the enum as JSON, then its large parts (the canvas, part
//! colours, ids, the pixels of a preview) as transferred objects.
#![cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
use super::{
    jobs::{Id, Slot},
    phases::Cycle,
    plan::Clock,
};
use serde::{Deserialize, Serialize};

/// Page to worker.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) enum ToWorker {
    /// The two canvases behind the interface follow: for live pictures, and above it for film.
    /// Sent once, before anything is shown.
    Canvas,
    /// A scene shader, sent once per worker. Views name it by `key`.
    Shader { key: u32, source: String },
    /// A mesh guide: the URL of its scene and its script (JSON). Sent once per worker.
    Guide { key: u32, scene: String, script: String },
    /// The stage shows this from now on.
    Show(Box<Show>),
    /// The stage is not visible.
    Hide,
    Job { id: Id, slot: Slot, work: Work },
    /// Forget every job older than `before`.
    Cancel { before: Id },
    /// The mesh packs the open view needs.
    Packs { mask: u64, home: bool, handheld: bool },
    /// The mesh packs a rail preview needs.
    Preview { mask: u64 },
    RetryPacks,
    /// The reader wants a performance report.
    Report,
}

/// Work beside the stage, done when the stage needs nothing.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) enum Work {
    /// A rail preview, returned as pixels.
    Thumb(Box<BodyJob>),
    /// Get a scene shader or a guide ready before it is opened.
    Warm { key: u32, handheld: bool },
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
    /// The device chooses the detail.
    pub auto: bool,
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
    /// The left leg swings through its walking cycle.
    pub walk: bool,
    /// The stage frame may use the coarse survey meshes and software limits; previews not.
    pub preview: bool,
    /// Cinematic finish: vignette strength (0 for print and diagram styles).
    pub vignette: f32,
    pub contrast: [f32; 4],
    /// Sub-LSB dither against banding in the studio gradient (off for flat styles).
    pub dither: bool,
    /// Transparent background with coverage alpha (rail previews).
    pub cutout: bool,
    /// Film grain in the delivered frame (organ close-ups), 0 for none.
    pub grain: f32,
    pub view: [f32; 24],
    /// Organ close-up look: surround tint (linear RGB) and strength (0 = studio).
    pub mood: [f32; 4],
    pub mask: u64,
    pub dimmed: Vec<usize>,
    /// Per part: 0 hidden, bit 31 non-pickable regional context, bits 24..30 pose segment, low
    /// 24 bits RGB; then as many opacities. Travels beside the JSON.
    #[serde(skip)]
    pub colors: Vec<u32>,
}

impl BodyJob {
    /// The open organ is the heart, shown close up: the only thing that moves is its beat.
    #[cfg(target_arch = "wasm32")]
    pub(crate) fn heart(&self) -> Option<&'static super::material::View> {
        let shown = |i: &usize| self.colors[i + 1] != 0 && self.colors[i + 1] & 0x8000_0000 == 0;
        (self.mood[3] >= 0.99 && super::material::group("heart:ventricles").iter().any(shown))
            .then(|| super::material::view("heart"))
            .flatten()
    }
}

pub(crate) use oculum_stage::{detail::Detail, guide::Pose, report::Facts, reproject::Params};

/// Worker to page.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) enum FromWorker {
    /// The module is loaded; jobs may be sent.
    Ready,
    Adapter { label: String, software: bool },
    Packs(Packs),
    /// The worker is busy but not stuck.
    Alive,
    /// The first picture of this worker is on the screen, so whatever stood in for it can go.
    Painted,
    /// What the worker is doing for view `id`, which has no picture yet.
    Working { id: Id, phase: Phase },
    /// A picture of view `id` is on the stage. Sent for the first one, and when structures
    /// have moved. A grid of ids may follow.
    Shown { id: Id, news: News },
    /// View `id` needs a GPU, and there is only a simulated one. The reader decides.
    Slow { id: Id },
    /// View `id` cannot be drawn. `fatal`: the renderer itself is broken, not just this view.
    Failed { id: Id, message: String, fatal: bool },
    /// What the reader gets for the detail of the open view.
    Speed(Speed),
    Report(Box<Facts>),
    /// Job `id` has ended. Sent exactly once per job. The pixels of a preview may follow.
    Done { id: Id, outcome: Outcome },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Speed {
    /// What suits the device, when that has changed.
    pub auto: Option<Detail>,
    /// ms of a full picture of the open view, how many the finished one consists of, and pictures
    /// a second while something moves.
    pub picture: f32,
    pub samples: u32,
    pub rate: f32,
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
    pub samples: u32,
    /// GPU time, unless it included a first use of a pipeline.
    pub gpu_ms: Option<f32>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) enum Outcome {
    /// RGBA pixels of a preview follow.
    Pixels([u32; 2]),
    /// Replaced by a newer job or cancelled.
    Dropped,
    /// None of its meshes has arrived yet.
    Empty,
    Warm,
    Failed(String),
}

/// A material, or a label of a guide step, that is visible in a scene picture.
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

/// Finds one point per material in a probe grid of (scene position, id): the visible cell
/// nearest to the middle of the material's visible area.
pub(crate) fn seen(cells: &[([f32; 3], f32)], [w, h]: [u32; 2]) -> Vec<Seen> {
    let mut buckets = vec![Vec::new(); 256];
    for (i, &(point, id)) in cells.iter().enumerate().take((w * h) as usize) {
        let id = id.round();
        if (1.0..=255.0).contains(&id) && point.iter().all(|v| v.is_finite()) {
            buckets[id as usize].push((i as u32 % w, i as u32 / w, point));
        }
    }
    buckets
        .into_iter()
        .enumerate()
        .filter_map(|(id, cells)| {
            let n = cells.len() as f32;
            let mean = |f: fn(&(u32, u32, [f32; 3])) -> u32| cells.iter().map(|c| f(c) as f32).sum::<f32>() / n;
            let (mx, my) = (mean(|c| c.0), mean(|c| c.1));
            let away = |c: &&(u32, u32, [f32; 3])| (c.0 as f32 - mx).powi(2) + (c.1 as f32 - my).powi(2);
            let &(x, y, point) = cells.iter().min_by(|a, b| away(a).total_cmp(&away(b)))?;
            Some(Seen {
                id: id as u32,
                at: [(x as f32 + 0.5) / w as f32, (y as f32 + 0.5) / h as f32],
                point,
                area: cells.len() as u32,
            })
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
            auto: true,
            hand: false,
            clock: Clock { t: 0.1, at: 1.8e12 + 0.25, playing: true, end: Some(9.) },
            cycle: Some(Cycle { period: 0.8, rate: 30. }),
            still: None,
            slow: false,
            busy: false,
            labels: true,
            calm: false,
            subject: u64::MAX,
            joins: false,
            space: Some(4),
            film: Some(super::super::film::Look { set: "a/manifest.json".into(), step: "b".into(), yaw: 30., pitch: 0., at: [0.5; 2], height: 1., next: vec![] }),
        };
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
        let found = seen(&cells, [w, h]);
        assert_eq!(found.iter().map(|s| (s.id, s.area)).collect::<Vec<_>>(), [(2, 9), (7, 24)]);
        assert_eq!(found[0].point, [4., 4., 1.]);
        let [x, y, _] = found[1].point;
        assert_eq!((x as i32 - 4).abs().max((y as i32 - 4).abs()), 3, "on the ring, not in its hole");
        assert!(seen(&[([f32::NAN; 3], 3.)], [1, 1]).is_empty());
    }
}
