//! Labels attach to a visible surface sample, never the projected centre of a
//! possibly hollow structure. Pack the two margins of the free viewport;
//! spill crowded or crossing callouts to another page.
use super::*;
use rune::{LineCap, Shape};

#[derive(Clone, Copy, Debug, Default)]
pub(in crate::body) struct Anchor {
    id: usize,
    point: [f32; 2],
    area: u32,
    run: u32,
}

/// Use the middle of a broad span of the actual ID. Tie-break in favour of
/// the image centre, so a nearly rectangular surface gets a central label.
pub(in crate::body) fn anchors(bytes: &[u8], w: u32, h: u32, alpha: bool) -> Vec<Anchor> {
    if w == 0 || h == 0 || bytes.len() != w as usize * h as usize * 4 {
        return Vec::new();
    }
    let mut list = vec![
        Anchor::default();
        if alpha {
            256
        } else {
            catalog().parts.len() + 1
        }
    ];
    for (y, row) in bytes.chunks_exact(4 * w as usize).enumerate() {
        let y = (y as f32 + 0.5) / h as f32;
        let mut start = 0;
        let mut id = 0;
        for (x, pixel) in row
            .as_chunks::<4>()
            .0
            .iter()
            .enumerate()
            .map(|(x, p)| {
                (
                    x,
                    if alpha {
                        p[3] as usize
                    } else {
                        u32::from_le_bytes(*p) as usize
                    },
                )
            })
            .chain([(w as usize, 0)])
        {
            if pixel == id {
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
            id = pixel;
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

fn pack(items: &[Item], [left, top, right, bottom]: Rect) -> Vec<Vec<Label>> {
    let mut pages: Vec<Vec<Label>> = Vec::new();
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
                    index,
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

fn mesh(b: &Body) -> Vec<Anchor> {
    if !b.current_frame() {
        return vec![];
    }
    thread_local! {
        static CACHE:std::cell::RefCell<Option<(u64,Vec<Anchor>)>>=const{std::cell::RefCell::new(None)};
    }
    CACHE.with_borrow_mut(|cache| {
        if let Some((key, data)) = cache
            && *key == b.key
        {
            return data.clone();
        }
        let data = anchors(&b.ids, b.size[0], b.size[1], false);
        *cache = Some((b.key, data.clone()));
        data
    })
}

fn items(b: &Body, w: f32, h: f32, photo: Option<zoom::photo::View>) -> Vec<Item> {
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
            zoom::tiles::visible()
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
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

pub(super) fn overlay(
    mut root: El,
    s: &AppState,
    w: f32,
    h: f32,
    photo: Option<zoom::photo::View>,
    moving: bool,
) -> El {
    let b = &s.body;
    if s.ui.sheet.is_some() || s.ui.atlas_tray || b.zoom.active && b.zoom.map_open {
        return root;
    }
    let compact = w < 760.;
    let inside = b.zoom.active || b.selected.is_some() || b.only.is_some();
    let active = s.ui.atlas_labels;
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
    let x = if compact {
        w - 50.
    } else {
        w - side_inset(w) - if inside { 241. } else { 190. }
    };
    let y = if compact {
        bottom - 42.
    } else if inside {
        h - 81.
    } else {
        h - 77.
    };
    let btn = btn_round(
        &crate::shell::icons::TAG,
        if active {
            "Hide annotations"
        } else {
            "Show annotations"
        },
        40.,
        |s| s.toggle_view_labels(),
    )
    .key("atlas-annotations")
    .absolute(x, y)
    .a11y_selected(active)
    .fill(float_fill())
    .border(1., if active { tint() } else { rim() });
    root = root.child(btn);
    if !active || moving {
        return root;
    }
    let top = if compact { 96. } else { 80. };
    let bounds = [
        rail + 7.,
        top,
        card - 7.,
        if compact { bottom - 46. } else { bottom },
    ];
    let mut entries = items(b, w, h, photo);
    entries.retain(|e| e.at[0] > 0. && e.at[0] < w && e.at[1] >= 0. && e.at[1] < h);
    entries.sort_by_key(|e| (std::cmp::Reverse(e.area.ilog2()), e.id));
    let pages = pack(&entries, bounds);
    if pages.is_empty() {
        if !b.zoom.active && b.atlas_system.is_none() && b.only.is_none() {
            root = root.children(labels_els(s, w, h, compact));
        }
        return root;
    }
    let count = pages.len();
    let current = s.ui.annotation_page % count;
    let mut lines = Shape::new().view_box(w, h);
    for l in &pages[current] {
        lines = lines
            .line(
                l.from,
                l.to,
                3.,
                LineCap::Round,
                Color::srgb(0x100d0b).alpha(0.65),
            )
            .line(l.from, l.to, 1.25, LineCap::Round, tint());
    }
    root = root.child(rune::canvas(lines).absolute(0., 0.).size(w, h).inert());
    for l in &pages[current] {
        let it = &entries[l.index];
        let [x, y, r, d] = l.rect;
        let id = it.id;
        let part = it.name.clone();
        root = root
            .child(
                el().absolute(l.from[0] - 3.5, l.from[1] - 3.5)
                    .size(7., 7.)
                    .radius(4.)
                    .border(1., float_fill())
                    .fill(tint())
                    .inert(),
            )
            .child(
                el().absolute(x, y)
                    .size(r - x, d - y)
                    .px(6.)
                    .center()
                    .radius(7.)
                    .fill(float_fill())
                    .border(1., rim())
                    .role("button")
                    .label(format!("Identify {part}"))
                    .focusable(true)
                    .hover_fill(Color::srgb(0x412b27))
                    .child(
                        text(part.clone())
                            .font(sans(11.8, 510.).lh(13.5))
                            .color(ink())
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
    if count > 1 {
        let pager = el()
            .absolute(x - 86., y + 3.)
            .size(80., 34.)
            .radius(16.)
            .center()
            .fill(float_fill())
            .border(1., rim())
            .key("annotation-next")
            .role("button")
            .label("Next annotations")
            .focusable(true)
            .child(
                text(format!("{} / {}  ›", current + 1, count))
                    .font(sans(12., 530.))
                    .color(tint()),
            )
            .on_press(move |s: &mut AppState, tx: &mut rune::Tx| {
                s.ui.annotation_page = (current + 1) % count;
                tx.instant();
            });
        root = root.child(pager);
    }
    root
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hollow_surface_and_dense_layout() {
        let mut pixels = vec![0; 4 * 15 * 15];
        for y in 0..15 {
            for x in 0..15 {
                if !(3..12).contains(&y) || !(3..12).contains(&x) {
                    pixels[4 * (y * 15 + x) + 3] = 17;
                }
            }
        }
        let a = anchors(&pixels, 15, 15, true);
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
            let pages = pack(&items, [0., 0., w, h]);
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
