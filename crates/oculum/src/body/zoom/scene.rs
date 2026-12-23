//! Explore scenes on the page: what the stage shows of the open level, and where its
//! structures are for labels and picking. One path for both renderers.
use super::super::{
    atlas::annotations::Anchor,
    detail,
    film,
    jobs::Slot,
    link::{self, Note},
    phases::Cycle,
    plan::Clock,
    quality,
    wire::{News, Params, Pose, Scene, Seen, Show},
};
use super::{
    guide::{self, Grid},
    motion::{self, Motion},
};
use rune::ElementShader;
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    hash::{DefaultHasher, Hash, Hasher},
};

/// What to draw.
pub(in crate::body) enum Source {
    /// A ray-marched scene.
    March(ElementShader),
    /// A step of a mesh guide.
    Guide { key: u32, pose: Pose, step: guide::Timing },
}

/// The level a view was made for.
#[derive(Clone, Copy, PartialEq)]
pub(in crate::body) struct Shot {
    chain: usize,
    level: usize,
}
impl Shot {
    fn of(z: &super::Ladder) -> Self {
        Self { chain: z.chain, level: z.level }
    }
}

#[derive(Default)]
struct State {
    /// The level on the stage.
    shown: Option<Shot>,
    points: Vec<Seen>,
    /// The moment they were found at: a guide's camera can move with time.
    at: f64,
    /// Labels under every point of a guide's picture, for picking.
    grid: Option<Grid>,
    of: Option<Shot>,
}
thread_local! {
    static STATE: RefCell<State> = RefCell::default();
}

/// Tells the worker what the stage shows now.
/// Views that only a GPU can draw, on a device that merely simulates one. It would stop the page
/// again and again, so it draws them only if the reader wants that, for this view.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::body) enum Slow {
    Offered,
    Drawing,
}
thread_local! {
    /// The view this is about, as in [`place_of`], and what the reader has decided.
    static SLOW: Cell<Option<(u64, Slow)>> = const { Cell::new(None) };
}
/// A guide counts as one view, with all its steps.
fn place_of(z: &super::Ladder) -> u64 {
    let mut hash = DefaultHasher::new();
    (z.chain().key, z.chain().mesh.is_none().then_some(z.level)).hash(&mut hash);
    hash.finish()
}
pub(in crate::body) fn slow(z: &super::Ladder) -> Option<Slow> {
    SLOW.get().filter(|(place, _)| *place == place_of(z)).map(|(_, slow)| slow)
}
/// The worker cannot draw the open view without the reader's consent.
pub(in crate::body) fn offer() {
    if let Some(place) = OPEN.get() {
        SLOW.set(Some((place, Slow::Offered)));
    }
}
pub(in crate::body) fn decide(z: &super::Ladder, draw: bool) {
    SLOW.set(Some((place_of(z), if draw { Slow::Drawing } else { Slow::Offered })));
}
thread_local! {
    static OPEN: Cell<Option<u64>> = const { Cell::new(None) };
}

pub(in crate::body) fn show(z: &super::Ladder, source: &Source, [w, h]: [f32; 2], density: f32, playing: bool, labels: bool, hand: bool) {
    let handheld = crate::web::handheld();
    let hash = |level: Option<usize>| {
        let mut hash = DefaultHasher::new();
        (z.chain().key, level).hash(&mut hash);
        hash.finish()
    };
    let turning = z.dive.is_some();
    let at = crate::web::wall();
    let level = z.current();
    let (scene, clock, cycle, still, space) = match source {
        Source::March(shader) => {
            let spec = shader.spec();
            let mut params: Params = shader.uniform_data().resolve().0;
            // Filled in by the worker: time, quality and size.
            super::at_time(&mut params, 0.);
            params[1][1] = 0.;
            params[15] = [0.; 4];
            let rate = if handheld { 15. } else { 30. };
            let shader = link::shader(spec.source(), spec.content_hash());
            // A dive shows two scenes.
            let motion = if turning { Motion::Free } else { motion(shader, spec.source(), i32::from(level.scene)) };
            (
                Scene::March { shader, params },
                match motion {
                    Motion::Still => Clock { t: 0., at, playing: false, end: None },
                    _ => Clock { t: super::physiology::moment(z), at, playing, end: None },
                },
                motion.period().map(|period| Cycle { period, rate }),
                None,
                (!turning).then(|| hash(Some(z.level)) as u32 | 1),
            )
        }
        Source::Guide { key, pose, step } => {
            let pose = Pose { t: 0., ..*pose };
            // The step begins when it is on the stage, not while it loads.
            let playing = playing && shows(z);
            (
                Scene::Guide { guide: *key, pose },
                Clock { t: f64::from(step.t), at, playing, end: step.end.map(f64::from) },
                step.period.map(|period| Cycle { period, rate: 24. }),
                Some(f64::from(step.still)),
                Some(hash(None) as u32 | 1),
            )
        }
    };
    OPEN.set(Some(place_of(z)));
    link::show(
        Note::Scene(Shot::of(z)),
        Show {
            id: 0,
            scene,
            size: quality::stage_size([w, h], density, handheld, detail::current()),
            handheld,
            points: [w as u32, h as u32],
            detail: detail::current(),
            auto: detail::chosen().is_none(),
            hand: hand && !turning,
            clock,
            cycle,
            still,
            slow: slow(z) == Some(Slow::Drawing),
            busy: quality::busy(hand || turning),
            labels,
            calm: super::calm(),
            subject: hash(Some(z.level)),
            // Both renderers draw the way from one level to the next themselves.
            joins: z.dive.is_some_and(|d| d.from.is_some()),
            space,
            film: film(z, source, w, h),
        },
    );
}

/// What moves in a scene, looked up once.
fn motion(shader: u32, source: &str, scene: i32) -> Motion {
    thread_local! { static KNOWN: RefCell<HashMap<(u32, i32), Motion>> = RefCell::default(); }
    KNOWN.with_borrow_mut(|k| *k.entry((shader, scene)).or_insert_with(|| motion::of(source, scene)))
}

/// Pictures made at build time that can stand in for a step of a guide.
fn film(z: &super::Ladder, source: &Source, w: f32, h: f32) -> Option<film::Look> {
    let Source::Guide { pose, .. } = source else { return None };
    let [yaw, pitch, zoom] = pose.orbit;
    let levels = z.chain().levels;
    Some(film::Look {
        set: z.chain().mesh.as_ref()?.film.clone()?,
        step: z.current().key.into(),
        yaw: yaw.to_degrees(),
        pitch: pitch.to_degrees(),
        at: [0.5 + pose.pan[0] * h / w.max(1.), 0.5 + pose.pan[1]],
        height: (-zoom).exp() / pose.fit.max(1e-3),
        next: [z.level + 1, z.level.wrapping_sub(1)].iter().filter_map(|&i| Some(levels.get(i)?.key.into())).collect(),
    })
}

/// The worker has put a picture of a level on the stage.
pub(in crate::body) fn shown(shot: Shot, news: News, ids: Option<Vec<u16>>) {
    STATE.with_borrow_mut(|s| {
        s.shown = Some(shot);
        if s.of != Some(shot) {
            (s.of, s.grid) = (Some(shot), None);
            s.points.clear();
        }
        if let Some(points) = news.anchors {
            (s.points, s.at) = (points, news.t);
        }
        if let (Some(labels), Some(size)) = (ids, news.ids) {
            s.grid = Some(Grid { labels, size });
        }
    });
    crate::perf::mark("scene-resolved", 1.);
    crate::perf::mark("scene-frame-worker", f64::from(news.gpu_ms.unwrap_or(0.)));
    crate::perf::mark("scene-resolved-kpx", f64::from(news.pixels) / 1e3);
}
/// The stage shows the open level.
pub(super) fn shows(z: &super::Ladder) -> bool {
    STATE.with_borrow(|s| s.shown == Some(Shot::of(z)))
}
/// The ladder closed or its level changed to a mesh section.
pub(in crate::body) fn clear() {
    STATE.take();
}

/// Gets a scene ready that is likely to be opened next. `key`: from `link`.
pub(super) fn warm(key: u32) {
    thread_local! { static WARMED: RefCell<Vec<u32>> = const { RefCell::new(Vec::new()) }; }
    if link::idle(Slot::Warm) && link::state() == 2 && !WARMED.with_borrow(|w| w.contains(&key)) {
        WARMED.with_borrow_mut(|w| w.push(key));
        link::warm(key);
    }
}

/// Changes when structures come into view or go.
pub(in crate::body) fn look() -> u64 {
    STATE.with_borrow(|s| {
        let mut ids: Vec<u32> = s.points.iter().map(|p| p.id).collect();
        ids.sort_unstable();
        let mut hash = DefaultHasher::new();
        ids.hash(&mut hash);
        hash.finish()
    })
}

/// Where the structures of this level are on the screen now. A structure that the last picture
/// did not show is hidden and not listed.
pub(in crate::body) fn visible(z: &super::Ladder, w: f32, h: f32, offset: f32) -> Vec<Anchor> {
    STATE.with_borrow(|s| {
        if s.of != Some(Shot::of(z)) {
            return Vec::new();
        }
        let guide = z.chain().mesh.is_some();
        let camera = guide.then(|| guide::camera(z, w, h, offset, s.at as f32)).flatten();
        s.points
            .iter()
            .filter_map(|p| {
                let (id, point) = match &camera {
                    Some(camera) => (guide::material(z, p.id)?, guide::place(camera, p.point, w / h.max(1.))?),
                    None if guide => return None,
                    None => (p.id as i32, super::project(z, p.point, w, h, offset)?),
                };
                Some(Anchor { id: id as usize, point, area: p.area, run: p.area })
            })
            .collect()
    })
}

/// The part of a guide's step at a point of the stage (0..1). `reach` in points.
pub(in crate::body) fn pick(z: &super::Ladder, at: [f32; 2], reach: f32, w: f32) -> Option<usize> {
    STATE.with_borrow(|s| {
        let grid = s.grid.as_ref().filter(|_| s.of == Some(Shot::of(z)))?;
        let cell = w / grid.size[0].max(1) as f32;
        let id = guide::material(z, grid.pick(at, (reach / cell).round() as i32)?)?;
        z.current().parts.iter().position(|p| p.mechanism.is_none() && p.id == id)
    })
}
