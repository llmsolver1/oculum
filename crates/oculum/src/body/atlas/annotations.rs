//! Labels of the atlas and the guides: small signs that hang on the surface and move with it.
//! This keeps their state and draws them; `signs` decides where they go.
//!
//! Points come from the renderers (`wire::seen`): the same one for as long as it can be seen.
//! They are projected with every frame, so nothing is searched for while the view moves.
use super::{
    board::{Board, Drawn, Found, View},
    signs::{self, Point, Rect, Track},
    *,
};
use crate::body::wire::{Seen, seen};
use rune::{LineCap, Live, LiveShape, Shape};
use std::{
    cell::{Cell, RefCell},
    collections::hash_map::DefaultHasher,
    hash::{Hash, Hasher},
};

/// Structures of which less can be seen get no label.
const LEAST: u32 = 5;

/* ------------------------------ points without depths --------------------------- */

/// Points on the structures of a picture whose renderer sends only their numbers: where the line of
/// sight meets an ellipsoid as large as the structure. Good enough to follow a turn until the next
/// picture; the renderers that know the depth send the points themselves.
pub(in crate::body) fn estimate(ids: &[u16], [w, h]: [u32; 2], camera: [f32; 8], stage: Point, before: &[Seen]) -> Vec<Seen> {
    if w == 0 || h == 0 || ids.len() != w as usize * h as usize {
        return vec![];
    }
    let [px, py, pz, half, yaw, pitch, pan_x, pan_y] = camera;
    let aspect = (stage[0] / stage[1].max(1.)).max(0.2);
    // The axes of the view in the body.
    let axes: [[f32; 3]; 3] = {
        let turned = [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]].map(|v| rotate_vec(v, yaw, pitch));
        std::array::from_fn(|row| std::array::from_fn(|i| turned[i][row]))
    };
    let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    // This runs on the page: a coarser grid does.
    let step = ((w * h) as f32 / 30_000.).sqrt().ceil().max(1.) as u32;
    let grid = [w.div_ceil(step), h.div_ceil(step)];
    let parts = &catalog().parts;
    let cells: Vec<([f32; 3], f32)> = (0..grid[0] * grid[1])
        .map(|i| {
            let [x, y] = [(i % grid[0]) * step, (i / grid[0]) * step];
            let id = ids[(y * w + x) as usize];
            let Some(part) = usize::from(id).checked_sub(1).and_then(|i| parts.get(i)) else { return ([0.; 3], 0.) };
            let across = (((x as f32 + 0.5) / w as f32 * 2. - 1.) - pan_x) * half * aspect;
            let up = ((1. - (y as f32 + 0.5) / h as f32 * 2.) - pan_y) * half;
            let at: [f32; 3] = std::array::from_fn(|k| [px, py, pz][k] + axes[0][k] * across + axes[1][k] * up);
            let [low, high] = part.bounds;
            let radius: [f32; 3] = std::array::from_fn(|k| ((high[k] - low[k]) * 0.5).max(1e-4));
            // In units of the radii the ellipsoid is a ball.
            let from: [f32; 3] = std::array::from_fn(|k| (at[k] - (high[k] + low[k]) * 0.5) / radius[k]);
            let dir: [f32; 3] = std::array::from_fn(|k| axes[2][k] / radius[k]);
            let (a, b) = (dot(dir, dir), dot(from, dir));
            let c = dot(from, from) - 1.;
            // The nearer hit, or the closest approach where the line passes by.
            let t = (-b + (b * b - a * c).max(0.).sqrt()) / a;
            (std::array::from_fn(|k| at[k] + axes[2][k] * t), f32::from(id))
        })
        .collect();
    let mut found = seen(&cells, grid, before);
    found.iter_mut().for_each(|s| s.area *= step * step);
    found
}

thread_local! {
    static BOARD: RefCell<Board> = RefCell::default();
    static DRAWN: RefCell<Vec<Drawn>> = const { RefCell::new(Vec::new()) };
    /// When the labels want to be drawn again (ms).
    static AGAIN: Cell<Option<f64>> = const { Cell::new(None) };
    static TRACK: RefCell<(u64, u64, Track)> = RefCell::default();
}

fn clock() -> f64 {
    #[cfg(target_arch = "wasm32")]
    return crate::web::wall();
    #[cfg(not(target_arch = "wasm32"))]
    {
        thread_local! { static START: std::time::Instant = std::time::Instant::now(); }
        START.with(|s| s.elapsed().as_secs_f64() * 1000.)
    }
}
/// Whether the labels want to move by themselves now. Otherwise it asks for that moment.
pub(in crate::body) fn due(tx: &mut rune::Tx) -> bool {
    if AGAIN.get().is_some_and(|due| due - clock() <= 1.) {
        AGAIN.set(None);
        return true;
    }
    ask(tx);
    false
}
/// Asks for the next moment that the labels need.
pub(in crate::body) fn ask(tx: &mut rune::Tx) {
    if let Some(due) = AGAIN.get() {
        tx.wake_after(std::time::Duration::from_secs_f64((due - clock()).max(1.) / 1000.));
    }
}
/// The same after a view has been built. That cannot ask for a `poll` itself: what it can ask for
/// is another view.
pub(in crate::body) fn wake() {
    #[cfg(target_arch = "wasm32")]
    if AGAIN.get().is_some() {
        crate::body::link::nudge();
    }
}

/* ----------------------------------- the layer ---------------------------------- */

/// What is on the screen. Names and lines hang on live values: while the same names are there,
/// they move and fade without a view of the page.
#[derive(Default)]
struct Layer {
    lines: LiveShape,
    /// Place of the text and its opacity.
    names: std::collections::HashMap<usize, (Live<[f32; 2]>, Live<f32>)>,
    /// The names that the last view has built.
    built: Option<u64>,
}
/// A name that cannot be seen is not to be hit either.
const AWAY: [f32; 2] = [-9999., -9999.];
impl Layer {
    /// Puts everything where it is now.
    fn show(&mut self, drawn: &[Drawn], w: f32, h: f32) {
        self.lines.set(strokes(drawn, w, h));
        for (id, (place, alpha)) in &self.names {
            match drawn.iter().find(|d| d.id == *id) {
                Some(d) => {
                    place.set([d.rect[0], d.rect[1]]);
                    alpha.set(d.alpha);
                }
                None => {
                    place.set(AWAY);
                    alpha.set(0.);
                }
            }
        }
    }
}
thread_local! { static LAYER: RefCell<Layer> = RefCell::default(); }

/// Of everything that a view builds: which names there are, on which side, and the pages.
fn built(board: &Board, page: usize) -> u64 {
    let mut hash = DefaultHasher::new();
    (board.count, page % board.count.max(1)).hash(&mut hash);
    for n in board.names(page) {
        (n.id, n.name, n.left, n.size.map(f32::to_bits)).hash(&mut hash);
    }
    hash.finish()
}
/// Moves the labels to where they belong now, without a view. `false`: other names belong there
/// than the last view has built.
pub(in crate::body) fn flow(s: &AppState, w: f32, h: f32) -> bool {
    let offset = if s.body.zoom.active { scene_offset(s, w, h) } else { 0. };
    prepare(s, w, h, None, offset, false);
    let now = BOARD.with_borrow(|b| (b.count > 0).then(|| built(b, s.ui.annotation_page)));
    LAYER.with_borrow_mut(|layer| {
        let same = now.is_some() && layer.built == now;
        if same {
            layer.show(&DRAWN.take(), w, h);
        }
        same
    })
}
/// What the button of a part is called.
#[cfg(test)]
pub(in crate::body) fn called(id: usize) -> String {
    format!("Identify {}", beautify(&catalog().parts[id].name))
}
/// Where the texts are on the screen, and how opaque.
#[cfg(test)]
pub(in crate::body) fn places() -> std::collections::BTreeMap<usize, [f32; 3]> {
    let of = |(id, (place, alpha)): (&usize, &(Live<[f32; 2]>, Live<f32>))| {
        let [x, y] = place.get();
        ([x, y] != AWAY).then(|| (*id, [x, y, alpha.get()]))
    };
    LAYER.with_borrow(|l| l.names.iter().filter_map(of).collect())
}

/* ------------------------------------- the view --------------------------------- */

/// Everything that changes which annotations belong to the view. The camera, the time and the page
/// are left out: they move labels, but do not replace them.
fn layout_key(s: &AppState, w: f32, h: f32, bounds: Rect) -> u64 {
    let b = &s.body;
    let mut hash = DefaultHasher::new();
    (w.to_bits(), h.to_bits(), bounds.map(f32::to_bits)).hash(&mut hash);
    (b.active, b.view_key(), b.selected, &b.atlas_title, &b.atlas_parent).hash(&mut hash);
    b.focused.as_ref().map(|f| f.station.key.as_str()).hash(&mut hash);
    b.zoom.active.hash(&mut hash);
    if b.zoom.active {
        (b.zoom.chain().key, b.zoom.current().key).hash(&mut hash);
    }
    hash.finish()
}
fn active_plan(s: &AppState, transition: bool) -> bool {
    let b = &s.body;
    s.ui.atlas_labels
        && s.ui.sheet.is_none()
        && !s.ui.atlas_tray
        && !(b.zoom.active && b.zoom.map_open)
        && !transition
}


/// How the body moves in the picture on the stage.
fn motion(b: &Body, shown: Option<wire::Stage>) -> living::Motion {
    let choice = choice::of(b);
    let (t, moves) = shown.map_or((0., 0), |s| (s.t, s.moves));
    let beats = choice.beats();
    living::Motion {
        female: f32::from(b.variant),
        breathing: if choice.walk { 0. } else { f32::from(moves) },
        t: t as f32,
        // The loop of a heart by itself is shorter than a breath.
        breath: if beats && moves == 2 { BREATH_REST } else { breath_at(t) },
        beat: if beats { (oculum_physiology::HEART_RATE_BPM / 60.) as f32 } else { 0. },
        stride: choice.walk.then(|| (t as f32 / STRIDE + 0.75).fract()),
    }
}
fn hash_of(values: &[f32]) -> u64 {
    let mut hash = DefaultHasher::new();
    values.iter().for_each(|v| v.to_bits().hash(&mut hash));
    hash.finish()
}

/// Works out the labels of this frame.
pub(super) fn prepare(s: &AppState, w: f32, h: f32, photo: Option<zoom::photo::View>, offset: f32, transition: bool) {
    DRAWN.with_borrow_mut(Vec::clear);
    AGAIN.set(None);
    if !active_plan(s, transition) {
        BOARD.take();
        return;
    }
    let b = &s.body;
    let compact = w < 760.;
    let inside = b.zoom.active || b.selected.is_some() || b.only.is_some();
    let [_, _, rail, card] = contrast_area(s, w, h);
    let bottom = if !compact { h - 128. } else if inside { h - mobile_card_height(h) - 104. } else { h - 114. };
    let bounds = [rail + 7., if compact { 96. } else { 80. }, card - 7., bottom];
    let scene = b.zoom.active && b.zoom.current().cut.is_none();
    let parts = || b.zoom.current().parts.iter().enumerate().filter(|(_, p)| p.mechanism.is_none());
    let part_of = |id: usize| parts().find(|(_, p)| p.id as usize == id).map(|(i, _)| i);
    let key = layout_key(s, w, h, bounds);
    let mut found: Vec<Found> = Vec::new();
    let mut news = 1;
    let mut playing = false;
    if let Some(p) = photo {
        // A photograph has places instead of points.
        found.extend(parts().filter_map(|(i, part)| {
            let [x, y, _] = part.landmark?;
            Some(Found { id: i, point: [p.origin[0] + x * p.side, p.origin[1] + y * p.side, 0.], rank: i as u32 })
        }));
    } else if scene {
        #[cfg(target_arch = "wasm32")]
        if let Some(points) = zoom::scene::points(&b.zoom) {
            news = points.news;
            playing = !b.zoom.paused && !zoom::calm() && !b.zoom.ended() && s.ui.sheet.is_none();
            let seen = points.seen.iter().filter_map(|&(id, point, _)| Some((part_of(id)?, point)));
            match zoom::step_time(&b.zoom).map(|(now, period)| (steer::shown().map_or(now, |s| s.t as f32), period)) {
                Some((now, period)) => TRACK.with_borrow_mut(|(of, last, track)| {
                    if std::mem::replace(of, key) != key {
                        track.clear();
                        *last = 0;
                    }
                    if std::mem::replace(last, news) != news {
                        track.add(period.map_or(points.t, |p| points.t.rem_euclid(p)), seen.collect());
                    }
                    found.extend(parts().filter_map(|(i, _)| Some(Found { id: i, point: track.at(i, now, period)?, rank: i as u32 })));
                }),
                None => found.extend(seen.map(|(i, point)| Found { id: i, point, rank: i as u32 })),
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        let _ = (part_of, TRACK.with(|_| ()), zoom::step_time(&b.zoom));
    } else if b.current_frame() {
        news = b.spots_news;
        found.extend(b.spots.iter().filter(|s| s.area >= LEAST).filter_map(|s| {
            let id = (s.id as usize).checked_sub(1).filter(|&i| i < catalog().parts.len())?;
            Some(Found { id, point: s.point, rank: u32::MAX - s.area.ilog2() })
        }));
    }
    let name = |id: usize| {
        if photo.is_some() || scene { b.zoom.current().parts[id].name.to_owned() } else { beautify(&catalog().parts[id].name) }
    };
    let placer = zoom::placer(&b.zoom, w, h, offset);
    // Where things are in the picture that is on the stage, not where the clock and the camera of
    // the page would have them.
    let shown = steer::shown().filter(|_| photo.is_none());
    let motion = (!scene && photo.is_none()).then(|| motion(b, shown));
    let place = |id: usize, point: [f32; 3]| -> Option<Point> {
        let point = motion.as_ref().map_or(point, |m| {
            let (segment, leaflet) = living::kind(id);
            living::place(point, segment, leaflet, m)
        });
        if let Some(stage) = shown {
            let p = oculum_stage::reproject::Mat4(stage.eye).apply([point[0], point[1], point[2], 1.]);
            let at = [(0.5 + 0.5 * p[0] / p[3]) * w, (0.5 - 0.5 * p[1] / p[3]) * h];
            return (p[3] > 0. && at.iter().all(|v| v.is_finite())).then_some(at);
        }
        if photo.is_some() {
            return Some([point[0], point[1]]);
        }
        let at = if scene { placer(point).map(|[x, y]| [x * w, y * h])? } else { let (x, y) = project(s, point, w, h); [x, y] };
        at.iter().all(|v| v.is_finite()).then_some(at)
    };
    let pose = {
        let z = &b.zoom;
        let mut pose = vec![z.yaw, z.pitch, z.zoom, z.pan[0], z.pan[1]];
        if !scene {
            pose.extend(b.camera(w, h));
        }
        // A picture that is still on its way to the camera moves the labels too. The camera of a
        // step that plays does so all the time.
        pose.extend(shown.filter(|_| !playing).iter().flat_map(|s| s.eye.iter().flatten().copied()));
        pose.extend(photo.map(|p| [p.origin[0], p.origin[1], p.side]).into_iter().flatten());
        hash_of(&pose)
    };
    let view = View {
        key,
        pose,
        news,
        resting: !b.dragging && !b.zoom.dragging && b.flight.is_none(),
        held: (b.dragging || b.zoom.dragging) && b.flight.is_none(),
        playing,
        calm: zoom::calm(),
        room: signs::Room { bounds, corner: detail_corner(s, w, h, compact) },
        most: if compact { 6 } else { 14 },
        widest: if compact { 122. } else { 150. },
        page: s.ui.annotation_page,
        found: &found,
        name: &name,
        place: &place,
    };
    let now = clock();
    let (drawn, again) = BOARD.with_borrow_mut(|board| board.frame(&view, now));
    AGAIN.set(again.map(|ms| now + ms));
    DRAWN.set(drawn);
}

pub(super) fn toggle(s: &AppState, size: f32) -> El {
    let active = s.ui.atlas_labels;
    btn_round(
        &crate::shell::icons::TAG,
        if active {
            "Hide annotations"
        } else {
            "Show annotations"
        },
        size,
        |s| s.toggle_view_labels(),
    )
    .key("atlas-annotations")
    .a11y_selected(active)
    .fill(float_fill())
    .border(1., if active { tint() } else { rim() })
}

/// The open page of labels and how many there are.
pub(super) fn pages(s: &AppState) -> (usize, usize) {
    let count = BOARD.with_borrow(|b| b.count);
    (s.ui.annotation_page % count.max(1), count)
}
pub(super) fn pager(s: &AppState) -> Option<El> {
    let count = BOARD.with_borrow(|b| b.count);
    if count <= 1 {
        return None;
    }
    let current = s.ui.annotation_page % count;
    Some(
        el()
            .key("annotation-next")
            .role("button")
            .label("Next annotations")
            .focusable(true)
            .size(80., 34.)
            .center()
            .radius(17.)
            .fill(float_fill())
            .border(1., rim())
            .hover_fill(Color::srgb(0x302728))
            .child(
                text(format!("{} / {}  ›", current + 1, count))
                    .font(sans(12., 530.))
                    .color(tint()),
            )
            .on_press(move |s: &mut AppState, tx: &mut rune::Tx| {
                s.ui.annotation_page = (current + 1) % count;
                tx.instant();
            }),
    )
}

/// The soft dark edge that keeps a name readable on bone.
fn shadows() -> [rune::TextShadow; 2] {
    let ink = Color::srgb(0x060505);
    [rune::TextShadow::new(0., 0., 7., ink.alpha(0.9)), rune::TextShadow::new(0., 1., 2., ink.alpha(0.95))]
}

/// The lines and their points.
fn strokes(drawn: &[Drawn], w: f32, h: f32) -> Shape {
    let mut lines = Shape::new().view_box(w, h);
    for d in drawn {
        let ink = Color::srgb(0x100d0b).alpha(0.6 * d.alpha);
        let pale = Color::srgb(0xfff1e2).alpha(0.92 * d.alpha);
        let [from, bend, to] = d.line;
        for (width, color) in [(3., ink), (1.1, pale)] {
            lines = lines.line(from, bend, width, LineCap::Round, color).line(bend, to, width, LineCap::Round, color);
        }
        let [x, y] = from;
        lines = lines.rounded_rect([x - 3., y - 3., 6., 6.], 3., ink).rounded_rect([x - 2., y - 2., 4., 4.], 2., pale);
    }
    lines
}

pub(super) fn overlay(mut root: El, s: &AppState, w: f32, h: f32, transition: bool) -> El {
    LAYER.with_borrow_mut(|l| l.built = None);
    if !active_plan(s, transition) {
        return root;
    }
    let b = &s.body;
    let page = s.ui.annotation_page;
    BOARD.with_borrow(|board| {
        if board.count == 0 {
            if !b.zoom.active && b.atlas_system.is_none() && b.only.is_none() {
                root = root.children(labels_els(s, w, h, w < 760.));
            }
            return root;
        }
        LAYER.with_borrow_mut(|layer| {
            layer.names = board.names(page).map(|n| (n.id, layer.names.remove(&n.id).unwrap_or_else(|| (Live::new(AWAY), Live::new(0.))))).collect();
            layer.built = Some(built(board, page));
            layer.show(&DRAWN.take(), w, h);
            root = root.child(rune::canvas_live(&layer.lines).absolute(0., 0.).size(w, h).inert());
            for n in board.names(page) {
                let (place, alpha) = &layer.names[&n.id];
                root = root.child(name(n, place, alpha));
            }
            root
        })
    })
}
/// A name as a button. Its place and opacity follow the live values.
fn name(n: board::Name, place: &Live<[f32; 2]>, alpha: &Live<f32>) -> El {
    let (id, part) = (n.id, n.name.to_owned());
    let lines = n.lines.iter().map(|line| {
        text(line.clone())
            .font(sans(11.8, 560.).lh(signs::LINE))
            .color(Color::srgb(0xfff7ee))
            .text_shadows(shadows())
            .single_line()
    });
    // The text begins at the end of its line, on whichever side it hangs.
    let text = col().children(lines);
    let text = if n.left { text.items_end() } else { text };
    let button = row().absolute(0., 0.).size(n.size[0], n.size[1]).px(5.).center_y();
    let button = if n.left { button.justify_end() } else { button };
    button
        .live_offset(place)
        .live_opacity(alpha)
        .key(format!("sign-{id}"))
        .role("button")
        .label(format!("Identify {part}"))
        .focusable(true)
        .child(text)
        .on_press(move |s: &mut AppState, tx: &mut rune::Tx| {
            let b = &mut s.body;
            if b.zoom.active && b.zoom.current().cut.is_none() {
                b.zoom.select(id);
            } else if b.zoom.active {
                b.spotlight = Some((vec![id], part.clone()));
            } else {
                atlas_open_part(s, id, None, true);
            }
            tx.instant();
        })
}

#[cfg(test)]
#[path = "annotations_tests.rs"]
mod tests;
