//! Illustrated teaching sections for structures smaller than the atlas meshes.
use super::*;
use oculum_content::{Content, Text, catalogue, tr};
use serde::{Deserialize, Serialize};
mod detail;
mod digestive;
mod ear;
mod kidney;
mod lung;

/// An illustrated diagram as written in a pack (section `explore_diagrams`): a titled group of
/// pages, each painted by a code drawing and annotated with numbered hotspots.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct DiagramDef {
    pub key: String,
    pub title: Text,
    pub pages: Vec<PageDef>,
}

impl Content for DiagramDef {
    const SECTION: &'static str = "explore_diagrams";
    fn key(&self) -> &str {
        &self.key
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct PageDef {
    pub key: String,
    pub title: Text,
    /// The code drawing painted on the page (`"ear.ossicles"`).
    pub drawing: String,
    /// In list order.
    pub hotspots: Vec<HotspotDef>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct HotspotDef {
    /// The drawing's anchor this marker sits on.
    pub key: String,
    pub name: Text,
    pub note: Text,
    /// Position in the 640 × 420 frame, for a marker the drawing has no anchor for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<[f32; 2]>,
}

struct Diagram {
    shape: rune::Shape,
    time: f32,
    scale: f32,
    /// Hotspot anchors the drawing placed, by key.
    anchors: Vec<(&'static str, [f32; 2])>,
    /// The page's hotspots: position, name and note, in list order.
    points: Vec<([f32; 2], &'static str, &'static str)>,
}
impl Diagram {
    fn take(&mut self) -> rune::Shape {
        std::mem::replace(&mut self.shape, rune::Shape::new())
    }
    fn line(&mut self, a: [f32; 2], b: [f32; 2], width: f32, ink: u32) {
        self.shape = self.take().line(
            a,
            b,
            (width * self.scale).max(0.55),
            rune::LineCap::Round,
            Color::srgb(ink),
        );
    }
    fn path(&mut self, pts: &[[f32; 2]], width: f32, ink: u32) {
        self.shape = self
            .take()
            .stroke(pts, (width * self.scale).max(0.55), Color::srgb(ink));
    }
    fn ellipse(&mut self, [x, y]: [f32; 2], [rx, ry]: [f32; 2], ink: u32) {
        let n = ((rx.max(ry) * self.scale).sqrt() * 5.).clamp(10., 64.) as usize;
        let pts = (0..n)
            .map(|k| {
                let a = std::f32::consts::TAU * k as f32 / n as f32;
                [x + rx * a.cos(), y + ry * a.sin()]
            })
            .collect::<Vec<_>>();
        self.shape = self.take().fill(pts, Color::srgb(ink));
    }
    fn rect(&mut self, bounds: [f32; 4], radius: f32, ink: u32) {
        self.shape = self.take().rounded_rect(bounds, radius, Color::srgb(ink));
    }
    /// Places the anchor of hotspot `key`; the page's data names and describes it.
    fn point(&mut self, p: [f32; 2], key: &'static str) {
        self.anchors.push((key, p));
    }
}

#[derive(Default)]
pub(super) struct Study {
    pub active: bool,
    group: usize,
    page: usize,
    selected: usize,
    time: f32,
    paused: bool,
    hide: bool,
}

/// A diagram from the packs with its titles resolved.
struct Group {
    title: &'static str,
    /// Page titles, in order.
    pages: Vec<&'static str>,
    def: &'static DiagramDef,
}

/// The diagrams of every loaded pack, resolved once per registry version.
struct Groups(Vec<Group>);

fn groups() -> &'static [Group] {
    &oculum_content::derive(|reg| {
        // Preserve the numeric slots used by existing atlas, tree and system links.
        let defs = catalogue::<DiagramDef>();
        let mut ordered: Vec<_> = defs.iter().enumerate().collect();
        ordered.sort_by_key(|(i, _)| defs.pack_of(*i).as_str() != "explore");
        Groups(
            ordered
                .into_iter()
                .map(|(_, def)| Group {
                    title: reg.text(&def.title),
                    pages: def.pages.iter().map(|p| reg.text(&p.title)).collect(),
                    def,
                })
                .collect(),
        )
    })
    .0
}

/// Group `g`, if present.
fn group(g: usize) -> Option<&'static Group> {
    groups().get(g)
}

/// The position of the diagram with this key (`"heart"`).
pub(super) fn group_index(key: &str) -> Option<usize> {
    groups().iter().position(|g| g.def.key == key)
}
pub(super) fn bookmark(m:&Study)->Option<[String;2]> {
    if !m.active {return None;}
    let d=group(m.group)?.def;
    Some([d.key.clone(), d.pages.get(m.page)?.key.clone()])
}
pub(super) fn restore(s:&mut AppState, [diagram,page]:&[String;2]) {
    if let Some(g)=group_index(diagram)
        && let Some(i)=groups()[g].def.pages.iter().position(|p|p.key==*page) {
        open(s,g,i);
    }
}
pub(super) fn count()->usize {groups().len()}

/// The open diagram: its group and page title.
pub(super) fn current(m: &Study) -> (usize, &'static str) {
    (m.group, pages(m.group).get(m.page).copied().unwrap_or(""))
}
pub(super) fn pages(g: usize) -> &'static [&'static str] {
    group(g).map_or(&[], |g| &g.pages)
}

/// The code drawing named by a page (`"ear.ossicles"`).
fn painter(name: &str) -> Option<fn(&mut Diagram)> {
    [
        detail::DRAWINGS,
        ear::DRAWINGS,
        lung::DRAWINGS,
        digestive::DRAWINGS,
        kidney::DRAWINGS,
    ]
    .into_iter()
    .flatten()
    .find(|(k, _)| *k == name)
    .map(|&(_, paint)| paint)
}

fn diagram(m: &Study, scale: f32) -> Diagram {
    let mut d = Diagram {
        time: m.time,
        shape: rune::Shape::new().view_box(640., 420.),
        scale,
        anchors: vec![],
        points: vec![],
    };
    let Some(page) = group(m.group).and_then(|g| g.def.pages.get(m.page)) else {
        return d;
    };
    if let Some(paint) = painter(&page.drawing) {
        paint(&mut d);
    }
    d.points = page
        .hotspots
        .iter()
        .filter_map(|h| {
            let at =
                h.at.or_else(|| d.anchors.iter().find(|(k, _)| *k == h.key).map(|&(_, p)| p))?;
            Some((at, tr(&h.name), tr(&h.note)))
        })
        .collect();
    d
}
pub(super) fn open(s: &mut AppState, group: usize, page: usize) {
    if pages(group).get(page).is_none() {
        return;
    }
    s.body.micro = Study {
        active: true,
        group,
        page,
        ..Default::default()
    };
    s.body.phone = phone::Sheet::None;
    s.body.other = false;
    s.body.hover = None;
}
pub(super) fn advance(b: &mut Body, t: f64, tx: &mut Tx) -> bool {
    let dt = (t - b.last_frame).clamp(0., 0.12) as f32;
    b.last_frame = t;
    if b.micro.paused {
        return false;
    }
    b.micro.time += dt;
    tx.wake_after(std::time::Duration::from_millis(40));
    true
}
pub(super) fn view(b: &Body, w: f32, h: f32) -> El {
    let m = &b.micro;
    let (g, page_title) = current(m);
    let wide = w >= if b.overview { 760. } else { 840. };
    let layout = super::atlas::StoryLayout::new(w, h);
    let forward = b.overview && m.page + 1 < pages(g).len();
    let max_w = if wide { w - 356. } else { w - 24. };
    let max_h = if wide { h - 126. } else {
        let bottom = if forward { layout.y - 200. } else { h - 210. };
        (h * 0.39).min(bottom)
    };
    let scale = (max_w / 640.).min(max_h / 420.).max(0.1);
    let (dw, dh) = (640. * scale, 420. * scale);
    let d = diagram(m, scale);
    let x = 12. + (max_w - dw) * 0.5;
    let y = if wide { 98. + (max_h - dh) * 0.5 } else { 101. };
    let n = pages(g).len().max(1);
    let prev = (m.page + n - 1) % n;
    let next = (m.page + 1) % n;
    let mut header = row()
        .absolute(12., 9.)
        .w(w - 24.)
        .gap(6.)
        .center_y()
        .child(chip("‹ Back", false, |s| s.body.micro.active = false).label("Back to the atlas"))
        .child(el().grow(1.));
    if n > 1 {
        header = header
            .child(chip("‹", false, move |s| open(s, g, prev)).label("Previous section"))
            .child(txt(format!("{} / {}", m.page + 1, n), 11., 600., TEXT))
            .child(chip("›", false, move |s| open(s, g, next)).label("Next section"));
    }
    header = header.child(chip(if m.paused { "Play" } else { "Pause" }, !m.paused, |s| {
        s.body.micro.paused = !s.body.micro.paused
    }));
    let mut stage = el()
        .size(w, h)
        .fill(BG)
        .child(header)
        .child(
            col()
                .absolute(14., 53.)
                .w(w - 28.)
                .gap(3.)
                .child(eyebrow(format!(
                    "{}  ·  ILLUSTRATION",
                    group(g).map_or("", |x| x.title).to_uppercase()
                )))
                .child(txt(page_title, 15., 650., TEXT).w_full().wrap()),
        )
        .child(rune::canvas(d.shape).absolute(x, y).size(dw, dh));
    let mut list = col().w_full().gap(7.);
    let select = |i| {
        move |s: &mut AppState| {
            s.body.micro.selected = i;
            s.body.micro.hide = false;
        }
    };
    for (i, &(p, name, _)) in d.points.iter().enumerate() {
        let active = i == m.selected;
        if !m.hide {
            stage = stage.child(
                el().absolute(x + p[0] * scale - 14., y + p[1] * scale - 14.)
                    .size(28., 28.)
                    .center()
                    .focusable(true)
                    .role("button")
                    .label(name)
                    .on_press(select(i))
                    .child(
                        el().size(21., 21.)
                            .center()
                            .radius(11.)
                            .fill(if active { GOLD } else { PANEL })
                            .border(1., GOLD)
                            .child(txt((i + 1).to_string(), 10., 700., if active { BG } else { TEXT })),
                    ),
            );
        }
        list = list.child(
            row()
                .w_full()
                .min_h(36.)
                .padding(8.)
                .radius(8.)
                .gap(7.)
                .center_y()
                .role("button")
                .label(name)
                .focusable(true)
                .on_press(select(i))
                .fill(if active { ACCENT_DIM } else { CARD })
                .hover_fill(CARD_HI)
                .child(txt(format!("{}", i + 1), 11., 700., GOLD))
                .child(txt(name, 11.8, 550., TEXT).grow(1.).min_w(0.).wrap()),
        );
    }
    let (px, py, pw) = if wide {
        (w - 328., 99., 316.)
    } else {
        (12., y + dh + 10., w - 24.)
    };
    let (label, description) = d
        .points
        .get(m.selected)
        .map_or(("", ""), |&(_, name, note)| (name, note));
    let bottom = if forward { layout.y } else { h };
    let panel = col()
        .absolute(px, py)
        .size(pw, (bottom - py - 10.).max(40.))
        .padding(13.)
        .gap(9.)
        .fill(PANEL)
        .radius(15.)
        .scroll(ScrollSpec { stick_bottom: false })
        .child(
            row()
                .w_full()
                .center_y()
                .gap(7.)
                .child(txt(label, 14., 650., GOLD).grow(1.).min_w(0.).wrap())
                .child(
                    chip(if m.hide { "Show" } else { "Hide" }, false, |s| {
                        s.body.micro.hide = !s.body.micro.hide
                    })
                    .label("Toggle markers"),
                ),
        )
        .child(para(description, 12., TEXT))
        .child(list)
        .child(rule_line())
        .child(eyebrow("MORE SECTIONS"));
    let mut groups_row = row().w_full().flex_wrap().gap(5.);
    for (j, other) in groups().iter().enumerate() {
        groups_row = groups_row.child(chip(other.title, g == j, move |s| open(s, j, 0)));
    }
    if forward {
        let label = pages(g)[next];
        stage = stage.child(layout.link("diagram-next", format!("Explore {label}"), label)
            .absolute(layout.x, layout.y)
            .on_press(move |s: &mut AppState| open(s, g, next)));
    }
    stage.child(scrollable(
        format!("micro-{g}-{}-{}", m.page, m.selected),
        panel.child(groups_row),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_section_has_in_frame_targets() {
        let mut count = 0;
        for g in 0..groups().len() {
            for page in 0..pages(g).len() {
                count += usize::from(g < 7);
                let d = diagram(
                    &Study {
                        group: g,
                        page,
                        ..Default::default()
                    },
                    0.5,
                );
                assert!(d.points.len() >= 3, "{}", pages(g)[page]);
                for ([x, y], title, note) in d.points {
                    assert!(
                        (0.0..640.).contains(&x) && (0.0..420.).contains(&y) && !note.is_empty(),
                        "{title}"
                    );
                }
            }
        }
        assert_eq!(count, 40);
    }

    /// Every page names a drawing that exists, every hotspot has a place, and every anchor a
    /// drawing sets is listed on its page (so no marker silently disappears).
    #[test]
    fn every_page_has_its_drawing_and_every_hotspot_a_place() {
        assert_eq!(oculum_content::Registry::embedded().check(), vec![]);
        assert!(
            catalogue::<DiagramDef>().errors().is_empty(),
            "{:?}",
            catalogue::<DiagramDef>().errors()
        );
        assert_eq!(
            &groups().iter().take(7).map(|g| g.def.key.as_str()).collect::<Vec<_>>(),
            &["tooth", "heart", "ear", "lung", "gut", "liver", "kidney"]
        );
        assert_eq!(
            groups()
                .iter()
                .take(7)
                .flat_map(|g| &g.def.pages)
                .map(|p| p.hotspots.len())
                .sum::<usize>(),
            206
        );
        let all: Vec<&str> = [
            detail::DRAWINGS,
            ear::DRAWINGS,
            lung::DRAWINGS,
            digestive::DRAWINGS,
            kidney::DRAWINGS,
        ]
        .into_iter()
        .flatten()
        .map(|(k, _)| *k)
        .collect();
        let mut unique = all.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), all.len(), "drawing names are unique");
        for g in groups() {
            assert!(!g.pages.is_empty(), "{}", g.def.key);
            let mut page_keys = std::collections::HashSet::new();
            for page in &g.def.pages {
                assert!(page_keys.insert(&page.key), "{}: repeated page {}", g.def.key, page.key);
                let paint =
                    painter(&page.drawing).unwrap_or_else(|| panic!("{}: no drawing {}", page.key, page.drawing));
                let mut d = Diagram {
                    time: 0.,
                    shape: rune::Shape::new(),
                    scale: 1.,
                    anchors: vec![],
                    points: vec![],
                };
                paint(&mut d);
                let mut hotspot_keys = std::collections::HashSet::new();
                for h in &page.hotspots {
                    assert!(hotspot_keys.insert(&h.key), "{}: repeated hotspot {}", page.key, h.key);
                    assert!(
                        h.at.is_some() || d.anchors.iter().any(|(k, _)| *k == h.key),
                        "{}: {} has no place",
                        page.key,
                        h.key
                    );
                }
                for (k, _) in &d.anchors {
                    assert!(
                        page.hotspots.iter().any(|h| h.key == *k),
                        "{}: anchor {k} is not listed",
                        page.key
                    );
                }
            }
        }
        assert_eq!(group_index("heart"), Some(1));
    }
}
