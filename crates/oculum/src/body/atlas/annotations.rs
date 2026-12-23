//! Labels of the atlas and the guides: small signs that hang on the surface and move with it.
//! This keeps their state and draws them; `signs` decides where they go.
//!
//! Points come from the renderers (`wire::seen`): the same one for as long as it can be seen.
//! They are projected with every frame, so nothing is searched for while the view moves.
use super::{
    board::{Board, Drawn, FRAME, Found, View},
    signs::{self, Point, Rect, Track},
    *,
};
use crate::body::wire::{Seen, seen};
use rune::{LineCap, Shape};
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
/// Whether the labels have moved by themselves. Called before every frame.
pub(in crate::body) fn advance(tx: &mut rune::Tx) -> bool {
    let Some(due) = AGAIN.get() else { return false };
    let left = due - clock();
    if left > 1. {
        tx.wake_after(std::time::Duration::from_secs_f64(left / 1000.));
        return false;
    }
    AGAIN.set(None);
    tx.wake_after(std::time::Duration::from_millis(FRAME as u64));
    true
}
/// Asks for the next frame that the labels need. Called while a frame is built.
pub(in crate::body) fn wake(cx: &rune::Cx<AppState>) {
    if let Some(due) = AGAIN.get() {
        cx.wake_at_unix(cx.unix_ms() + (due - clock()).max(1.) as i64);
    }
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
            match zoom::step_time(&b.zoom) {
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
    let place = |point: [f32; 3]| -> Option<Point> {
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
        room: signs::Room { bounds, corner: detail_corner(card, bottom, compact) },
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
fn shadows(alpha: f32) -> [rune::TextShadow; 2] {
    let ink = Color::srgb(0x060505);
    [rune::TextShadow::new(0., 0., 7., ink.alpha(0.9 * alpha)), rune::TextShadow::new(0., 1., 2., ink.alpha(0.95 * alpha))]
}

pub(super) fn overlay(mut root: El, s: &AppState, w: f32, h: f32, transition: bool) -> El {
    if !active_plan(s, transition) {
        return root;
    }
    let b = &s.body;
    if BOARD.with_borrow(|b| b.count) == 0 {
        if !b.zoom.active && b.atlas_system.is_none() && b.only.is_none() {
            root = root.children(labels_els(s, w, h, w < 760.));
        }
        return root;
    }
    let drawn = DRAWN.take();
    let mut lines = Shape::new().view_box(w, h);
    for d in &drawn {
        let ink = Color::srgb(0x100d0b).alpha(0.6 * d.alpha);
        let pale = Color::srgb(0xfff1e2).alpha(0.92 * d.alpha);
        let [from, bend, to] = d.line;
        for (width, color) in [(3., ink), (1.1, pale)] {
            lines = lines.line(from, bend, width, LineCap::Round, color).line(bend, to, width, LineCap::Round, color);
        }
        let [x, y] = from;
        lines = lines.rounded_rect([x - 3., y - 3., 6., 6.], 3., ink).rounded_rect([x - 2., y - 2., 4., 4.], 2., pale);
    }
    root = root.child(rune::canvas(lines).absolute(0., 0.).size(w, h).inert());
    for d in drawn {
        let [x, y, r, b] = d.rect;
        let (id, part) = (d.id, d.name.clone());
        let lines = d.lines.into_iter().map(|line| {
            text(line)
                .font(sans(11.8, 560.).lh(signs::LINE))
                .color(Color::srgb(0xfff7ee).alpha(d.alpha))
                .text_shadows(shadows(d.alpha))
                .single_line()
        });
        // The text begins at the end of its line, on whichever side it hangs.
        let name = col().children(lines);
        let name = if d.left { name.items_end() } else { name };
        root = root.child(
            { let place = row().absolute(x, y).size(r - x, b - y).px(5.).center_y(); if d.left { place.justify_end() } else { place } }
                .key(format!("sign-{id}"))
                .role("button")
                .label(format!("Identify {part}"))
                .focusable(true)
                .child(name)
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
                }),
        );
    }
    root
}

#[cfg(test)]
#[path = "annotations_tests.rs"]
mod tests;
