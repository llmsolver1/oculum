//! The film source in the render worker: loads pictures that were made at build time and draws
//! them on a 2D canvas above the live one. It needs no GPU. Decoding runs on the browser's own
//! threads; nothing here waits.
use super::{
    cpu,
    film::{self, Kind, Look, Manifest, affordable, nearest, wanted},
    reproject,
    source::PictureSource,
    wire::{Scene, Show},
};
use std::{cell::RefCell, collections::HashMap, rc::Rc};
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{ImageBitmap, OffscreenCanvas, OffscreenCanvasRenderingContext2d};

/// Downloads at once.
const LINES: usize = 4;
/// Bytes of decoded pictures.
const MEMORY: f32 = 160e6;
const MEMORY_HANDHELD: f32 = 64e6;
/// Time a picture takes to fade into the next one: another side of the scene, or another step.
const TURN: f64 = 110.;
const CHANGE: f64 = 240.;

enum State {
    Loading,
    Ready(ImageBitmap),
    Failed,
}
impl Drop for State {
    fn drop(&mut self) {
        if let State::Ready(bitmap) = self {
            bitmap.close();
        }
    }
}
#[derive(Default)]
struct Set {
    /// `Err`: there is none.
    manifest: Option<Result<Rc<Manifest>, ()>>,
    pictures: HashMap<usize, State>,
}

/// A picture on the canvas.
#[derive(Clone, PartialEq)]
struct Shown {
    set: String,
    index: usize,
}

pub(super) struct Reel {
    canvas: OffscreenCanvas,
    context: OffscreenCanvasRenderingContext2d,
    sets: HashMap<String, Set>,
    show: Option<Rc<Show>>,
    /// The most pictures to have now. 0: the live source does without.
    most: usize,
    shown: Option<Shown>,
    fading: Option<(Shown, f64, f64)>,
    /// What the canvas looks like, to leave it alone when nothing changes.
    drawn: Option<(Shown, Look, f32, [u32; 2])>,
}
thread_local! {
    static REEL: RefCell<Option<Reel>> = const { RefCell::new(None) };
}
/// Runs `f` on the film source, once the page has given it a canvas.
pub(super) fn with<T>(f: impl FnOnce(&mut Reel) -> T) -> Option<T> {
    REEL.with_borrow_mut(|r| r.as_mut().map(f))
}
pub(super) fn open(canvas: OffscreenCanvas) {
    let context = canvas.get_context("2d").ok().flatten().and_then(|c| c.dyn_into().ok());
    REEL.set(context.map(|context| Reel {
        canvas,
        context,
        sets: HashMap::new(),
        show: None,
        most: 0,
        shown: None,
        fading: None,
        drawn: None,
    }));
}

/// The look for the open view. The atlas has one camera per view in the manifest; the pictures
/// move with the reader's pan and zoom exactly.
fn look(show: &Show, manifest: Option<&Manifest>) -> Option<Look> {
    let mut look = show.film.clone()?;
    if let Scene::Body(job) = &show.scene
        && let Some(camera) = manifest.and_then(|m| m.views.get(&look.step))
    {
        let v = &job.view;
        let now = reproject::body([v[0], v[1], v[2], v[3], v[4], v[5], v[12], v[13]], v[6]);
        let [x, y, z] = camera.centre;
        let p = now.matrix.apply([x, y, z, 1.]);
        look.at = [0.5 + 0.5 * p[0], 0.5 - 0.5 * p[1]];
        look.height = camera.half / v[3].max(1e-6);
    }
    Some(look)
}

impl Reel {
    fn manifest(&self, show: &Show) -> Option<&Result<Rc<Manifest>, ()>> {
        self.sets.get(&show.film.as_ref()?.set)?.manifest.as_ref()
    }
    /// Whether there are pictures of `show`. `None`: not known yet.
    pub(super) fn has(&self, show: &Show) -> Option<bool> {
        if cpu::draws(show) {
            return Some(true);
        }
        let Some(film) = &show.film else { return Some(false) };
        self.manifest(show).map(|m| m.as_ref().is_ok_and(|m| m.has(&film.step)))
    }
    /// Finds out whether there are pictures of a view, without loading any.
    pub(super) fn ask(&mut self, show: &Show) {
        if cpu::draws(show) {
            return;
        }
        let Some(url) = show.film.as_ref().map(|f| f.set.clone()) else { return };
        if self.sets.contains_key(&url) {
            return;
        }
        self.sets.insert(url.clone(), Set::default());
        spawn_local(async move {
            // Most views have no film. The list of this build's files says so without a request.
            let text = async {
                if !crate::web::known(&url).await {
                    return None;
                }
                String::from_utf8(crate::web::load(&url, "raw").await.ok()?.to_vec()).ok()
            };
            let manifest = match text.await.map(|t| Manifest::parse(&t)) {
                Some(Ok(manifest)) => Ok(Rc::new(manifest)),
                Some(Err(message)) => {
                    web_sys::console::warn_1(&format!("{url}: {message}").into());
                    Err(())
                }
                None => Err(()),
            };
            with(|r| {
                if let Some(set) = r.sets.get_mut(&url) {
                    set.manifest = Some(manifest);
                }
                r.fill();
            });
            super::stage::arrived();
        });
    }
    /// The time a view shows, inside its loop, and whether that is not its resting moment.
    fn time(show: &Show, now: f64) -> (f32, bool) {
        let t = show.clock.time(now);
        let t = show.cycle.map_or(t, |c| t.rem_euclid(f64::from(c.period).max(1e-3)));
        let moves = show.clock.runs(now) || show.still.is_some_and(|still| (still - t).abs() > 0.05);
        (t as f32, moves)
    }
    /// The best picture that is here.
    fn pick(&self, now: f64) -> Option<(Shown, Look, Rc<Manifest>)> {
        let show = self.show.as_ref()?;
        let manifest = self.manifest(show)?.clone().ok()?;
        let look = look(show, Some(&manifest))?;
        let pictures = &self.sets.get(&look.set)?.pictures;
        let (t, moves) = Self::time(show, now);
        let index = nearest(&manifest, &look, t, moves, |i| matches!(pictures.get(&i), Some(State::Ready(_))))?;
        Some((Shown { set: look.set.clone(), index }, look, manifest))
    }
    /// Loads up to `most` pictures from now on.
    pub(super) fn load(&mut self, most: usize) {
        if std::mem::replace(&mut self.most, most) != most {
            self.fill();
        }
    }
    /// The live source has the stage: frees the memory.
    pub(super) fn forget(&mut self) {
        self.sets.values_mut().for_each(|s| s.pictures.retain(|_, p| matches!(p, State::Loading | State::Failed)));
    }
    /// Starts the most useful downloads and forgets what is no longer useful.
    fn fill(&mut self) {
        let Some(show) = self.show.clone().filter(|_| self.most > 0) else { return };
        let Some(Ok(manifest)) = self.manifest(&show).cloned() else { return };
        let Some(look) = look(&show, Some(&manifest)) else { return };
        let (t, moves) = Self::time(&show, super::worker::wall());
        let mut order = wanted(&manifest, &look, t, moves);
        order.truncate(affordable(&manifest, &order, if show.handheld { MEMORY_HANDHELD } else { MEMORY }).min(self.most));
        // What is on the canvas stays until something else is.
        let kept: Vec<usize> = [&self.shown, &self.fading.as_ref().map(|f| f.0.clone())]
            .into_iter()
            .flatten()
            .filter(|s| s.set == look.set)
            .map(|s| s.index)
            .collect();
        let base = look.set.rsplit_once('/').map_or("", |b| b.0).to_owned();
        let Some(set) = self.sets.get_mut(&look.set) else { return };
        set.pictures.retain(|i, s| matches!(s, State::Loading) || order.contains(i) || kept.contains(i));
        let free = LINES.saturating_sub(set.pictures.values().filter(|s| matches!(s, State::Loading)).count());
        for index in order.into_iter().filter(|i| !set.pictures.contains_key(i)).take(free).collect::<Vec<_>>() {
            set.pictures.insert(index, State::Loading);
            let (url, key) = (format!("{base}/{}", manifest.pictures[index].file), look.set.clone());
            spawn_local(async move {
                let state = decode(&url).await.map_or(State::Failed, State::Ready);
                if matches!(state, State::Failed) {
                    web_sys::console::warn_1(&format!("{url}: this picture could not be loaded").into());
                }
                with(|r| {
                    if let Some(set) = r.sets.get_mut(&key) {
                        set.pictures.insert(index, state);
                    }
                    r.fill();
                });
                super::stage::arrived();
            });
        }
    }
    /// The Retry button: failed downloads may be tried again.
    pub(super) fn retry(&mut self) {
        self.sets.retain(|_, s| !matches!(s.manifest, Some(Err(()))));
        self.sets.values_mut().for_each(|s| s.pictures.retain(|_, p| !matches!(p, State::Failed)));
        if let Some(show) = self.show.clone() {
            self.ask(&show);
        }
        self.fill();
    }
    fn draw(&self, what: &Shown, look: &Look, alpha: f64, stage: [f32; 2]) {
        let Some(State::Ready(bitmap)) = self.sets.get(&what.set).and_then(|s| s.pictures.get(&what.index)) else { return };
        self.context.set_global_alpha(alpha);
        for (from, to) in film::place(look, [bitmap.width(), bitmap.height()], stage) {
            let ([sx, sy, sw, sh], [dx, dy, dw, dh]) = (from.map(f64::from), to.map(f64::from));
            let _ = self.context.draw_image_with_image_bitmap_and_sw_and_sh_and_dx_and_dy_and_dw_and_dh(bitmap, sx, sy, sw, sh, dx, dy, dw, dh);
        }
    }
}

async fn decode(url: &str) -> Option<ImageBitmap> {
    let bytes = crate::web::load(url, "raw").await.ok()?;
    let blob = web_sys::Blob::new_with_u8_array_sequence(&js_sys::Array::of1(&bytes)).ok()?;
    let global: web_sys::WorkerGlobalScope = js_sys::global().unchecked_into();
    JsFuture::from(global.create_image_bitmap_with_blob(&blob).ok()?).await.ok()?.dyn_into().ok()
}

impl PictureSource<Show> for Reel {
    fn show(&mut self, view: &Rc<Show>, active: bool, _now: f64) {
        self.show = Some(view.clone());
        if active {
            self.most = usize::MAX;
            self.ask(view);
        }
        self.fill();
    }
    fn ready(&self, now: f64) -> bool {
        if self.show.as_ref().is_some_and(|s| cpu::draws(s)) {
            return cpu::ready();
        }
        self.pick(now).is_some()
    }
    fn paint(&mut self, opacity: f32, now: f64) -> bool {
        let Some(size) = self.show.as_ref().map(|s| s.size) else { return false };
        if self.show.as_ref().is_some_and(|s| cpu::draws(s)) {
            let again = cpu::paint(&self.canvas, &self.context, size);
            // A film that comes next paints over it.
            (self.drawn, self.shown, self.fading) = (None, None, None);
            return again;
        }
        if [self.canvas.width(), self.canvas.height()] != size {
            self.canvas.set_width(size[0]);
            self.canvas.set_height(size[1]);
            self.drawn = None;
        }
        let stage = size.map(|v| v as f32);
        let clear = |r: &Self| r.context.clear_rect(0., 0., f64::from(stage[0]), f64::from(stage[1]));
        let picked = self.pick(now).filter(|_| opacity > 0.);
        let Some((what, look, manifest)) = picked else {
            // Without a picture of this step the last one stays, as long as this source is chosen.
            if opacity <= 0. && self.drawn.take().is_some() {
                clear(self);
                (self.shown, self.fading) = (None, None);
            }
            return false;
        };
        let show = self.show.clone().unwrap();
        if let Some(old) = self.shown.clone().filter(|old| *old != what) {
            let kind = |s: &Shown| (s.set == what.set).then(|| manifest.pictures.get(s.index)).flatten();
            let time = match (kind(&old), kind(&what)) {
                // Neighbours of one motion follow each other.
                (Some(a), Some(b)) if a.step == b.step && (a.kind, b.kind) == (Kind::Motion, Kind::Motion) => 0.,
                (Some(a), Some(b)) if a.step == b.step => TURN,
                _ => CHANGE,
            };
            self.fading = (time > 0. && !show.calm).then_some((old, now, time));
        }
        self.shown = Some(what.clone());
        let share = self.fading.as_ref().map_or(1., |(_, since, time)| ((now - since) / time).clamp(0., 1.));
        let moving = show.clock.runs(now);
        let state = (what.clone(), look.clone(), opacity, size);
        if share < 1. || self.drawn.as_ref() != Some(&state) {
            clear(self);
            self.context.set_global_alpha(f64::from(opacity));
            self.context.set_fill_style_str(manifest.background.as_deref().unwrap_or("#0b0d11"));
            self.context.fill_rect(0., 0., f64::from(stage[0]), f64::from(stage[1]));
            if let Some((old, ..)) = self.fading.as_ref().filter(|_| share < 1.) {
                self.draw(old, &look, f64::from(opacity), stage);
            }
            self.draw(&what, &look, f64::from(opacity) * share, stage);
            self.drawn = Some(state);
        }
        if share >= 1. {
            self.fading = None;
        }
        // The next picture of the motion, or a side that should be loaded for a new camera.
        self.fill();
        share < 1. || moving
    }
}
