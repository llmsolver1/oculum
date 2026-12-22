//! Fixed annotation labels and live leaders. Each label's screen rectangle is
//! packed once for the current view and page; as the anatomy moves, only the
//! leader endpoint follows the visible surface sample (or its 3D projection
//! while a procedural scene is in motion).
use super::*;
use rune::{LineCap, Shape};
use std::{
    cell::RefCell,
    collections::{HashMap, hash_map::DefaultHasher},
    hash::{Hash, Hasher},
};

#[derive(Clone, Copy, Debug, Default)]
pub(in crate::body) struct Anchor {
    pub(in crate::body) id: usize,
    pub(in crate::body) point: [f32; 2],
    pub(in crate::body) area: u32,
    pub(in crate::body) run: u32,
}

/// Use the middle of a broad span of the actual ID. Tie-break in favour of
/// the image centre, so a nearly rectangular surface gets a central label.
pub(in crate::body) fn anchors(ids: &[u16], w: u32, h: u32) -> Vec<Anchor> {
    if w == 0 || h == 0 || ids.len() != w as usize * h as usize {
        return Vec::new();
    }
    let mut list = vec![Anchor::default(); catalog().parts.len() + 1];
    for (y, row) in ids.chunks_exact(w as usize).enumerate() {
        let y = (y as f32 + 0.5) / h as f32;
        let mut start = 0;
        let mut id = 0;
        for (x, cell) in row.iter().map(|&c| usize::from(c)).chain([0]).enumerate() {
            if cell == id {
                continue;
            }
            if id > 0
                && let Some(a) = list.get_mut(id)
            {
                let len = (x - start) as u32;
                a.area += len;
                if len > a.run || (len == a.run && (y - 0.5).abs() < (a.point[1] - 0.5).abs()) {
                    a.id = id;
                    a.run = len;
                    a.point = [(x + start) as f32 / (2. * w as f32), y];
                }
            }
            start = x;
            id = cell;
        }
    }
    list.retain(|a| a.area > 0);
    list
}

type Point = [f32; 2];
type Rect = [f32; 4];
#[derive(Clone, Copy, Debug)]
struct Label {
    index: usize,
    rect: Rect,
    from: Point,
    to: Point,
}
fn cross(a: Point, b: Point, c: Point) -> f32 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}
fn intersects(a: Point, b: Point, c: Point, d: Point) -> bool {
    (0..2).all(|i| a[i].min(b[i]) <= c[i].max(d[i]) && c[i].min(d[i]) <= a[i].max(b[i]))
        && cross(a, b, c) * cross(a, b, d) <= 0.
        && cross(c, d, a) * cross(c, d, b) <= 0.
}
fn through(a: Point, b: Point, [l, t, r, d]: Rect) -> bool {
    let (l, t, r, d) = (l - 3., t - 3., r + 3., d + 3.);
    (a[0] >= l && a[0] <= r && a[1] >= t && a[1] <= d)
        || [[l, t], [r, t], [r, d], [l, d], [l, t]]
            .windows(2)
            .any(|p| intersects(a, b, p[0], p[1]))
}
fn conflict(a: &Label, b: &Label) -> bool {
    let [l, t, r, d] = a.rect;
    let [x, y, u, v] = b.rect;
    (r + 3. > x && u + 3. > l && d + 3. > y && v + 3. > t)
        || through(a.from, a.to, b.rect)
        || through(b.from, b.to, a.rect)
        || intersects(a.from, a.to, b.from, b.to)
        || (a.from[0] - b.from[0]).hypot(a.from[1] - b.from[1]) < 10.
}
struct Item {
    name: String,
    id: usize,
    at: Point,
    area: u32,
}

/// Places `items` on pages without overlaps. `pages` may already hold labels that stay.
fn pack(items: &[Item], [left, top, right, bottom]: Rect, mut pages: Vec<Vec<Label>>) -> Vec<Vec<Label>> {
    let kept = pages.iter().map(Vec::len).sum::<usize>();
    let width = (right - left) * 0.39;
    let capacity = ((bottom - top) / 30.).floor().max(1.) as usize * 2;
    for (index, item) in items.iter().enumerate() {
        let [x, y] = item.at;
        let max_w = width.min(180.);
        let label_w = (item.name.chars().count() as f32 * 6.5 + 19.).clamp(54., max_w.max(54.));
        let lines = ((item.name.chars().count() as f32 * 6.7) / (label_w - 13.))
            .ceil()
            .max(1.);
        let height = (14. * lines + 12.).min((bottom - top).max(22.));
        let mut options = Vec::new();
        for on_left in [x < (left + right) * 0.5, x >= (left + right) * 0.5] {
            let l = if on_left { left } else { right - label_w };
            let end = if on_left { l + label_w } else { l };
            if (if on_left { x - end } else { end - x }) < 8. {
                continue;
            }
            for step in 0..=(((bottom - top) / 14.).ceil() as i32).max(1) {
                let offset = ((step + 1) / 2) as f32 * 28. * if step % 2 == 0 { -1. } else { 1. };
                let t = (y - height * 0.5 + offset).clamp(top, (bottom - height).max(top));
                options.push(Label {
                    index: kept + index,
                    rect: [l, t, l + label_w, t + height],
                    from: [x, y],
                    to: [end, t + height * 0.5],
                });
            }
        }
        // Prefer short leaders. Try the other side when a label would
        // obscure its own anchor or a previously placed leader.
        options.sort_by(|a, b| {
            let distance = |l: &Label| (x - l.to[0]).abs() + 1.5 * (y - l.to[1]).abs();
            distance(a).total_cmp(&distance(b))
        });
        if options.is_empty() {
            continue;
        }
        let mut placed = false;
        // Bound packing work on whole-body frames with hundreds of visible
        // surfaces. Earlier complete pages remain stable as later parts arrive.
        let start = pages.len().saturating_sub(3);
        for page in &mut pages[start..] {
            if page.len() >= capacity {
                continue;
            }
            if let Some(label) = options
                .iter()
                .find(|l| page.iter().all(|other| !conflict(l, other)))
            {
                page.push(*label);
                placed = true;
                break;
            }
        }
        if !placed {
            pages.push(vec![options[0]]);
        }
    }
    pages
}

/// A packed label with a frozen rectangle on screen. `id` is the same stable
/// identity used by live `Item`s, so changing camera never changes the box.
#[derive(Clone, Debug)]
struct Slot {
    id: usize,
    name: String,
    rect: Rect,
    to: Point,
}
struct Layout {
    key: u64,
    pages: Vec<Vec<Slot>>,
    /// The picture the labels were last matched with.
    seen: u64,
}
struct Plan {
    count: usize,
    slots: Vec<Slot>,
}
thread_local! {
    static LAYOUT: RefCell<Option<Layout>> = RefCell::new(None);
    static PLAN: RefCell<Plan> = RefCell::new(Plan { count: 0, slots: Vec::new() });
}

/// Identity of the displayed picking frame ignoring animation time, breathing
/// phase and delivered resolution. Normalized anchors stay valid across those
/// changes, so re-scanning the ID plane wasted main-thread time and made leaders
/// hop between equally long runs.
fn mesh_frame_key(b: &Body) -> u64 {
    let mut hash = DefaultHasher::new();
    b.view_key().hash(&mut hash);
    b.stage.map(f32::to_bits).hash(&mut hash);
    b.plane.hash(&mut hash);
    b.cut.to_bits().hash(&mut hash);
    b.selected.hash(&mut hash);
    b.presented_camera
        .map(|camera| camera.map(f32::to_bits))
        .hash(&mut hash);
    // Geometry/pose of the delivered pick pair: detailed pack arrivals, hiding,
    // cut changes or muscle motion invalidate; style, breathing phase and
    // delivered resolution do not.
    b.presented_geometry.hash(&mut hash);
    hash.finish()
}

fn camera_key(b: &Body) -> u64 {
    let mut hash = DefaultHasher::new();
    b.presented_camera
        .map(|camera| camera.map(f32::to_bits))
        .hash(&mut hash);
    hash.finish()
}

fn pixel_id(b: &Body, x: i32, y: i32) -> usize {
    let (w, h) = (b.size[0] as i32, b.size[1] as i32);
    if x < 0 || y < 0 || x >= w || y >= h {
        return 0;
    }
    b.ids.get(y as usize * b.size[0] as usize + x as usize).map_or(0, |&id| usize::from(id))
}

/// Keep a leader on the same visible surface patch when a new ID frame only
/// changes which horizontal run is longest. Returns whether the previous point
/// should replace the freshly detected one.
fn hold_previous(previous: [f32; 2], fresh: [f32; 2], same_patch: bool) -> bool {
    if !same_patch {
        return false;
    }
    let jump = (fresh[0] - previous[0]).hypot(fresh[1] - previous[1]);
    jump < 0.004 || jump > 0.12
}

thread_local! {
    static MESH_CACHE: RefCell<Option<(u64, Vec<Anchor>)>> = const { RefCell::new(None) };
    /// Previous anchors for the same view *and camera*, so hysteresis only absorbs
    /// re-render/run flips while a moving camera still follows fresh projections.
    static ANCHOR_TRACK: RefCell<Option<(u64, u64, HashMap<usize, [f32; 2]>)>> = const { RefCell::new(None) };
}

fn mesh(b: &Body) -> Vec<Anchor> {
    if !b.current_frame() {
        return vec![];
    }
    let key = mesh_frame_key(b);
    let mut data = MESH_CACHE.with_borrow_mut(|cache| {
        if let Some((cached, data)) = cache
            && *cached == key
        {
            return Some(data.clone());
        }
        None
    });
    if let Some(data) = data.take() {
        return data;
    }
    #[cfg(target_arch = "wasm32")]
    let anchor_started = crate::perf::now();
    let mut fresh = anchors(&b.ids, b.size[0], b.size[1]);
    #[cfg(target_arch = "wasm32")]
    crate::perf::mark("label-anchors", crate::perf::now() - anchor_started);
    let view = b.view_key();
    let camera = camera_key(b);
    ANCHOR_TRACK.with_borrow_mut(|track| {
        let previous = match track.as_ref() {
            Some((tracked, tracked_camera, points))
                if *tracked == view && *tracked_camera == camera => Some(points),
            _ => None,
        };
        if let Some(previous) = previous {
            for anchor in &mut fresh {
                let Some(&point) = previous.get(&anchor.id) else {
                    continue;
                };
                // Keep the leader glued to the same visible surface patch instead of
                // hopping to whichever horizontal run happens to be longest this frame.
                let px = (point[0] * b.size[0] as f32).floor() as i32;
                let py = (point[1] * b.size[1] as f32).floor() as i32;
                let same_patch = pixel_id(b, px, py) == anchor.id;
                if hold_previous(point, anchor.point, same_patch) {
                    anchor.point = point;
                }
            }
        }
        let points: HashMap<usize, [f32; 2]> =
            fresh.iter().map(|a| (a.id, a.point)).collect();
        *track = Some((view, camera, points));
    });
    MESH_CACHE.with_borrow_mut(|cache| *cache = Some((key, fresh.clone())));
    fresh
}

fn items(
    b: &Body,
    w: f32,
    h: f32,
    photo: Option<zoom::photo::View>,
    offset: f32,
) -> Vec<Item> {
    if let Some(p) = photo {
        return b
            .zoom
            .current()
            .parts
            .iter()
            .enumerate()
            .filter_map(|(id, part)| {
                let [x, y, _] = part.landmark?;
                Some(Item {
                    id,
                    name: part.name.into(),
                    at: [p.origin[0] + x * p.side, p.origin[1] + y * p.side],
                    area: 1,
                })
            })
            .collect();
    }
    let procedural = b.zoom.active && b.zoom.current().cut.is_none();
    let points = if procedural {
        #[cfg(target_arch = "wasm32")]
        {
            zoom::scene::visible(&b.zoom, w, h, offset)
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = offset;
            Vec::new()
        }
    } else {
        mesh(b)
    };
    points
        .into_iter()
        .filter_map(|a| {
            let (id, name) = if procedural {
                let (i, p) = b
                    .zoom
                    .current()
                    .parts
                    .iter()
                    .enumerate()
                    .find(|(_, p)| p.mechanism.is_none() && p.id as usize == a.id)?;
                (i, p.name.to_owned())
            } else {
                let i = a.id.checked_sub(1)?;
                (i, beautify(&catalog().parts.get(i)?.name))
            };
            Some(Item {
                id,
                name,
                at: [a.point[0] * w, a.point[1] * h],
                area: a.area,
            })
        })
        .collect()
}

/// Everything that changes which annotations belong to the view. Camera pose,
/// animation time and label page are deliberately excluded: those may move a
/// leader, but never a label rectangle.
fn layout_key(s: &AppState, w: f32, h: f32, bounds: Rect) -> u64 {
    let b = &s.body;
    let mut hash = DefaultHasher::new();
    w.to_bits().hash(&mut hash);
    h.to_bits().hash(&mut hash);
    bounds.map(f32::to_bits).hash(&mut hash);
    b.active.hash(&mut hash);
    b.view_key().hash(&mut hash);
    b.selected.hash(&mut hash);
    b.atlas_title.hash(&mut hash);
    b.atlas_parent.hash(&mut hash);
    b.focused
        .as_ref()
        .map(|f| f.station.key.as_str())
        .hash(&mut hash);
    b.zoom.active.hash(&mut hash);
    if b.zoom.active {
        let z = &b.zoom;
        z.chain.hash(&mut hash);
        z.level.hash(&mut hash);
        z.chain().key.hash(&mut hash);
        z.current().key.hash(&mut hash);
        z.current().scene.hash(&mut hash);
        z.current().photograph.hash(&mut hash);
    }
    hash.finish()
}

/// Changes when structures may have come into view or gone.
fn picture_key(b: &Body) -> u64 {
    let mut hash = DefaultHasher::new();
    if b.zoom.active && b.zoom.current().cut.is_none() {
        #[cfg(target_arch = "wasm32")]
        zoom::scene::look().hash(&mut hash);
    } else {
        mesh_frame_key(b).hash(&mut hash);
    }
    hash.finish()
}

/// Labels for the structures in view. One that was there keeps its place, one that is hidden
/// now goes, and new ones take free space.
fn arrange(entries: Vec<Item>, old: Vec<Vec<Slot>>, bounds: Rect) -> Vec<Vec<Slot>> {
    let at: HashMap<usize, Point> = entries.iter().map(|e| (e.id, e.at)).collect();
    let mut kept: Vec<Slot> = Vec::new();
    let mut pages: Vec<Vec<Label>> = Vec::new();
    for page in old {
        let mut labels = Vec::new();
        for slot in page {
            if let Some(&from) = at.get(&slot.id) {
                labels.push(Label { index: kept.len(), rect: slot.rect, from, to: slot.to });
                kept.push(slot);
            }
        }
        if !labels.is_empty() {
            pages.push(labels);
        }
    }
    let new: Vec<Item> = entries.into_iter().filter(|e| kept.iter().all(|k| k.id != e.id)).collect();
    pack(&new, bounds, pages)
        .into_iter()
        .map(|page| {
            page.into_iter()
                .map(|l| match l.index.checked_sub(kept.len()) {
                    None => kept[l.index].clone(),
                    Some(i) => Slot { id: new[i].id, name: new[i].name.clone(), rect: l.rect, to: l.to },
                })
                .collect()
        })
        .collect()
}

fn active_plan(s: &AppState, transition: bool) -> bool {
    let b = &s.body;
    s.ui.atlas_labels
        && s.ui.sheet.is_none()
        && !s.ui.atlas_tray
        && !(b.zoom.active && b.zoom.map_open)
        && !transition
}

/// Pack the current view once. Later frames reuse those rectangles and only
/// resolve the live anchor position for each slot.
pub(super) fn prepare(
    s: &AppState,
    w: f32,
    h: f32,
    photo: Option<zoom::photo::View>,
    offset: f32,
    transition: bool,
) {
    if !active_plan(s, transition) {
        PLAN.with_borrow_mut(|p| p.count = 0);
        return;
    }
    let b = &s.body;
    let compact = w < 760.;
    let inside = b.zoom.active || b.selected.is_some() || b.only.is_some();
    let [_, _, rail, card] = contrast_area(s, w, h);
    let bottom = if compact {
        h - if inside {
            mobile_card_height(h) + 58.
        } else {
            68.
        }
    } else {
        h - 128.
    };
    let top = if compact { 96. } else { 80. };
    let bounds = [
        rail + 7.,
        top,
        card - 7.,
        if compact { bottom - 46. } else { bottom },
    ];
    let key = layout_key(s, w, h, bounds);
    // While the view moves, labels keep their places and lose their leaders one by one.
    let resting = !b.dragging && !b.zoom.dragging && b.flight.is_none();
    let (count, slots) = LAYOUT.with_borrow_mut(|layout| {
        let fresh = layout.as_ref().is_none_or(|l| l.key != key);
        let picture = picture_key(b);
        if fresh || (resting && layout.as_ref().is_some_and(|l| l.seen != picture)) {
            let mut entries = items(b, w, h, photo, offset);
            entries.retain(|e| e.at[0] > 0. && e.at[0] < w && e.at[1] >= 0. && e.at[1] < h);
            entries.sort_by_key(|e| (std::cmp::Reverse(e.area.ilog2()), e.id));
            let old = layout.take().filter(|_| !fresh).map(|l| l.pages).unwrap_or_default();
            let pages = arrange(entries, old, bounds);
            if pages.is_empty() {
                return (0, Vec::new());
            }
            *layout = Some(Layout { key, pages, seen: picture });
        }
        let Some(layout) = layout else { return (0, Vec::new()) };
        let count = layout.pages.len();
        let current = s.ui.annotation_page % count;
        (count, layout.pages[current].clone())
    });
    PLAN.with_borrow_mut(|p| {
        p.count = count;
        p.slots = slots;
    });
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

pub(super) fn pager(s: &AppState) -> Option<El> {
    let count = PLAN.with_borrow(|p| p.count);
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

pub(super) fn overlay(
    mut root: El,
    s: &AppState,
    w: f32,
    h: f32,
    photo: Option<zoom::photo::View>,
    offset: f32,
    transition: bool,
) -> El {
    if !active_plan(s, transition) {
        return root;
    }
    let b = &s.body;
    let compact = w < 760.;
    let (count, slots) = PLAN.with_borrow(|p| (p.count, p.slots.clone()));
    if count == 0 {
        if !b.zoom.active && b.atlas_system.is_none() && b.only.is_none() {
            root = root.children(labels_els(s, w, h, compact));
        }
        return root;
    }
    // Latest visible samples: the label boxes above are never recomputed here.
    let positions: HashMap<usize, Point> = items(b, w, h, photo, offset)
        .into_iter()
        .map(|item| (item.id, item.at))
        .collect();
    let mut lines = Shape::new().view_box(w, h);
    let mut markers = Vec::new();
    for slot in &slots {
        let Some(&from) = positions.get(&slot.id) else {
            continue;
        };
        if from[0] < -1. || from[0] > w + 1. || from[1] < -1. || from[1] > h + 1. {
            continue;
        }
        lines = lines
            .line(
                from,
                slot.to,
                3.,
                LineCap::Round,
                Color::srgb(0x100d0b).alpha(0.65),
            )
            .line(from, slot.to, 1.25, LineCap::Round, tint());
        markers.push(from);
    }
    root = root.child(rune::canvas(lines).absolute(0., 0.).size(w, h).inert());
    for from in markers {
        root = root.child(
            el().absolute(from[0] - 3.5, from[1] - 3.5)
                .size(7., 7.)
                .radius(4.)
                .border(1., float_fill())
                .fill(tint())
                .inert(),
        );
    }
    // A label without a visible structure would point at nothing.
    for slot in slots.iter().filter(|slot| positions.contains_key(&slot.id)) {
        let [x, y, r, d] = slot.rect;
        let id = slot.id;
        let part = slot.name.clone();
        root = root.child(
            // Plain text with a live leader: no filled plate behind the label.
            el().absolute(x, y)
                .size(r - x, d - y)
                .px(6.)
                .center()
                .role("button")
                .label(format!("Identify {part}"))
                .focusable(true)
                .child(
                    text(part.clone())
                        .font(sans(11.8, 540.).lh(13.5))
                        .color(Color::srgb(0xfff7ee))
                        .w_full()
                        .wrap_anywhere(),
                )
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
mod tests {
    use super::*;
    #[test]
    fn mesh_anchor_cache_key_ignores_resolution_but_tracks_geometry_and_stage() {
        let mut b = Body::new();
        b.stage = [900., 650.];
        b.size = [408, 294];
        b.presented_view = b.view_key();
        b.presented_camera = Some([0.1, 0.2, 0.3, 1., 0.2, -0.1, 0., 0.]);
        b.presented_geometry = 7;
        let base = mesh_frame_key(&b);
        b.size = [816, 588];
        assert_eq!(mesh_frame_key(&b), base, "delivered resolution must reuse normalized anchors");
        b.stage = [1000., 700.];
        assert_ne!(mesh_frame_key(&b), base, "a new stage aspect must rescan");
        b.stage = [900., 650.];
        b.presented_geometry = 8;
        assert_ne!(mesh_frame_key(&b), base, "new picking geometry must rescan");
    }

    #[test]
    fn leader_hysteresis_holds_still_under_jitter_and_run_flips() {
        let previous = [0.50, 0.40];
        // Sub-pixel jitter snaps back to the established point.
        assert!(hold_previous(previous, [0.501, 0.4005], true));
        // A long horizontal run flip elsewhere on the same part must not teleport the leader.
        assert!(hold_previous(previous, [0.80, 0.65], true));
        // A genuine camera move (small, smooth) follows the fresh anchor.
        assert!(!hold_previous(previous, [0.54, 0.43], true));
        // If the old patch is no longer visible, release immediately.
        assert!(!hold_previous(previous, [0.80, 0.65], false));
    }

    /// STATE-20, RENDER-15: after a turn, hidden structures lose their labels, visible ones
    /// keep theirs in place, and new ones get one.
    #[test]
    fn labels_follow_what_is_visible() {
        let item = |id: usize, x: f32, y: f32| Item { id, name: format!("Structure {id}"), at: [x, y], area: 9 };
        let bounds = [0., 0., 700., 500.];
        let before = arrange((0..12).map(|i| item(i, 300. + 9. * i as f32, 30. + 38. * i as f32)).collect(), vec![], bounds);
        let place = |pages: &[Vec<Slot>], id: usize| pages.iter().flatten().find(|s| s.id == id).map(|s| s.rect);
        let after = arrange((6..18).map(|i| item(i, 280. + 7. * i as f32, 20. + 26. * i as f32)).collect(), before.clone(), bounds);
        for id in 0..6 {
            assert!(place(&before, id).is_some() && place(&after, id).is_none(), "{id} is hidden");
        }
        for id in 6..12 {
            assert_eq!(place(&before, id), place(&after, id), "{id} stays");
        }
        for id in 12..18 {
            assert!(place(&after, id).is_some(), "{id} came into view");
        }
        for page in &after {
            for (i, a) in page.iter().enumerate() {
                let [l, t, r, d] = a.rect;
                assert!(page[..i].iter().all(|b| r <= b.rect[0] || b.rect[2] <= l || d <= b.rect[1] || b.rect[3] <= t));
            }
        }
    }

    #[test]
    fn hollow_surface_and_dense_layout() {
        let mut pixels = vec![0u16; 15 * 15];
        for y in 0..15 {
            for x in 0..15 {
                if !(3..12).contains(&y) || !(3..12).contains(&x) {
                    pixels[y * 15 + x] = 17;
                }
            }
        }
        let a = anchors(&pixels, 15, 15);
        assert_eq!(a.len(), 1);
        assert_eq!(a[0].id, 17);
        assert!((a[0].point[1] - 0.5).abs() > 0.25);
        for (w, h) in [(306., 128.), (465., 348.), (750., 620.)] {
            let items = (0..92)
                .map(|id| Item {
                    id,
                    at: [w * 0.5 + (id % 7) as f32 * 3., 10. + id as f32 * h / 104.],
                    name: format!("Structure {id}"),
                    area: 5,
                })
                .collect::<Vec<_>>();
            let pages = pack(&items, [0., 0., w, h], vec![]);
            assert_eq!(pages.iter().map(Vec::len).sum::<usize>(), items.len());
            for page in pages {
                for (i, l) in page.iter().enumerate() {
                    let [x, y, r, d] = l.rect;
                    assert!(x >= 0. && y >= 0. && r <= w + 0.01 && d <= h + 0.01);
                    assert!(page[..i].iter().all(|o| !conflict(l, o)));
                }
            }
        }
    }
}
