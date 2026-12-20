//! Linked MR reformats. Data and landmarks: scripts/scans.py.
use super::{Body, chip};
use crate::{eye::mri::cache::Asset, state::AppState, theme::*};
use rune::{
    Color, Drag, El, Key, Phase, Pixels, ScrollSpec, TextEdit, Tx, WheelEvent, col, el, row,
    text_input,
};
use std::{cell::RefCell, rc::Rc};

const AXES: [[usize; 3]; 3] = [[0, 1, 2], [0, 2, 1], [1, 2, 0]];
const PLANES: [&str; 3] = ["Axial", "Coronal", "Sagittal"];
const OPTIONS_WIDTH: f32 = 1010.;
const DIRECTIONS: [[&str; 4]; 3] = [
    ["R", "L", "A", "P"],
    ["R", "L", "S", "I"],
    ["A", "P", "S", "I"],
];
type Point = [usize; 3];

struct Study {
    name: &'static str,
    dims: Point,
    mm: [f32; 3],
    landmarks: &'static [(&'static str, Point)],
}

const STUDIES: [Study; 3] = [
    Study {
        name: "Brain",
        dims: [133, 170, 129],
        mm: [1.; 3],
        landmarks: &[
            ("R lateral ventricle", [59, 59, 56]),
            ("Corpus callosum", [66, 44, 55]),
            ("Pons", [66, 91, 97]),
            ("Cerebellum", [43, 125, 106]),
            ("White matter", [92, 79, 40]),
            ("Deep gray matter", [76, 87, 64]),
        ],
    },
    Study {
        name: "Abdomen",
        dims: [192, 144, 41],
        mm: [380. / 192., 285. / 144., 6.],
        landmarks: &[
            ("Liver", [52, 79, 15]),
            ("R kidney", [54, 85, 33]),
            ("L kidney", [139, 86, 28]),
            ("Spleen", [142, 99, 19]),
            ("Aorta", [101, 87, 10]),
            ("Stomach", [132, 65, 16]),
            ("Spinal cord", [93, 94, 27]),
        ],
    },
    Study {
        name: "Right hip",
        dims: [160, 160, 54],
        mm: [1.5, 1.5, 7.],
        landmarks: &[
            ("Femoral head", [91, 81, 3]),
            ("Hip bone", [105, 100, 4]),
            ("Gluteus maximus", [55, 123, 9]),
            ("Iliopsoas", [90, 53, 1]),
            ("Bladder", [142, 67, 2]),
        ],
    },
];

fn request(study: usize) -> Rc<Asset<Vec<u8>>> {
    thread_local! {
        static SCANS: RefCell<[Option<Rc<Asset<Vec<u8>>>>; 3]> = const { RefCell::new([None, None, None]) };
    }
    SCANS.with_borrow_mut(|slots| {
        Asset::request(
            &mut slots[study],
            #[cfg(all(target_arch = "wasm32", not(test)))]
            [
                "anatomy/scans/brain.bin",
                "anatomy/scans/abdomen.bin",
                "anatomy/scans/hip.bin",
            ][study],
            #[cfg(any(not(target_arch = "wasm32"), test))]
            match study {
                0 => include_bytes!("../../../../apps/web/anatomy/scans/brain.bin"),
                1 => include_bytes!("../../../../apps/web/anatomy/scans/abdomen.bin"),
                _ => include_bytes!("../../../../apps/web/anatomy/scans/hip.bin"),
            },
            move |bytes| {
                if study == 0 {
                    brain(&bytes)
                } else {
                    (bytes.len() == STUDIES[study].dims.iter().product::<usize>()).then_some(bytes)
                }
            },
        )
    })
}

fn brain(mut bytes: &[u8]) -> Option<Vec<u8>> {
    let mut voxels = vec![0; STUDIES[0].dims.iter().product()];
    for row in voxels.chunks_exact_mut(STUDIES[0].dims[0]) {
        let (start, len) = (*bytes.first()? as usize, *bytes.get(1)? as usize);
        row.get_mut(start..start + len)?
            .copy_from_slice(bytes.get(2..2 + len)?);
        bytes = &bytes[2 + len..];
    }
    bytes.is_empty().then_some(voxels)
}

#[test]
fn regional_volumes_match_dimensions_and_reject_bad_runs() {
    for (i, study) in STUDIES.iter().enumerate() {
        let data = request(i).ready().unwrap();
        assert_eq!(data.len(), study.dims.iter().product::<usize>());
    }
    assert!(brain(&[0, 3, 42]).is_none());
    assert!(brain(&[133, 1, 42]).is_none());
}

#[derive(Default)]
pub(super) struct Scans {
    pub active: bool,
    study: usize,
    plane: usize,
    cursor: Point,
    guides: bool,
    contrast: bool,
    search: TextEdit,
    expanded: bool,
    inspector: bool,
    zoom: u8,
    pinch: f32,
    focus: Point,
    pending: Option<Rc<Asset<Vec<u8>>>>,
    data: Option<Rc<Vec<u8>>>,
    images: [Pixels; 3],
}

impl Scans {
    fn select(&mut self, study: usize, landmark: Option<usize>) {
        self.study = study;
        self.plane = 0;
        self.contrast = false;
        self.search = TextEdit::default();
        self.expanded = false;
        self.inspector = false;
        self.zoom = 0;
        self.cursor = STUDIES[study].landmarks[landmark.unwrap_or(0)].1;
        self.guides = landmark.is_some();
        self.load();
    }

    fn load(&mut self) {
        let asset = request(self.study);
        self.data = asset.ready();
        self.pending = self.data.is_none().then_some(asset);
        self.refresh();
    }

    fn magnify(&mut self, delta: i8) {
        self.zoom = self.zoom.saturating_add_signed(delta).min(6);
        self.focus = self.cursor;
    }

    fn set_plane(&mut self, plane: usize) {
        self.plane = plane;
        self.focus = self.cursor;
    }

    fn step(&mut self, delta: f32) {
        let axis = AXES[self.plane][2];
        self.slice(axis, self.cursor[axis] as f32 + delta);
    }

    fn locate(&mut self, point: Point) {
        self.cursor = point;
        self.guides = true;
        self.refresh();
    }

    fn slice(&mut self, axis: usize, n: f32) {
        self.cursor[axis] = (n.round() as usize).min(STUDIES[self.study].dims[axis] - 1);
        self.refresh();
    }

    fn refresh(&self) {
        let dims = STUDIES[self.study].dims;
        let stride = [1, dims[0], dims[0] * dims[1]];
        let Some(data) = &self.data else { return };
        for (i, [a, b, c]) in AXES.into_iter().enumerate() {
            let mut rgba = Vec::with_capacity(dims[a] * dims[b] * 4);
            for y in 0..dims[b] {
                let base = self.cursor[c] * stride[c] + y * stride[b];
                for x in 0..dims[a] {
                    let mut v = data[base + x * stride[a]];
                    if self.contrast {
                        v = (i16::from(v) * 2 - 80).clamp(0, 255) as u8;
                    }
                    rgba.extend_from_slice(&[v, v, v, 255]);
                }
            }
            self.images[i].set(dims[a] as u32, dims[b] as u32, rgba);
        }
    }

    fn panel(&self, w: f32, h: f32) -> El {
        let plane = self.plane;
        let study = &STUDIES[self.study];
        let [a, b, c] = AXES[plane];
        let extent = |axis: usize| study.dims[axis] as f32 * study.mm[axis];
        let scale =
            ((w - 12.) / extent(a)).min((h - 16.) / extent(b)) * 1.25_f32.powi(self.zoom.into());
        let (iw, ih) = (scale * extent(a), scale * extent(b));
        let origin = |axis: usize, space: f32, size: f32| {
            if size <= space {
                (space - size) / 2.
            } else {
                (space / 2. - (self.focus[axis] as f32 + 0.5) * study.mm[axis] * scale)
                    .clamp(space - size, 0.)
            }
        };
        let mut image = el()
            .absolute(origin(a, w, iw), origin(b, h, ih))
            .size(iw, ih)
            .pixels(&self.images[plane])
            .on_drag(move |s: &mut AppState, d: &mut Drag, tx: &mut Tx| {
                if d.phase == Phase::Up {
                    return;
                }
                let v = &mut s.body.scans;
                let mut p = v.cursor;
                for (axis, t) in [(a, d.x / d.w), (b, d.y / d.h)] {
                    let n = STUDIES[v.study].dims[axis];
                    p[axis] = ((t * n as f32) as usize).min(n - 1);
                }
                v.locate(p);
                tx.instant();
            });
        if self.guides {
            let center = |axis: usize| (self.cursor[axis] as f32 + 0.5) * study.mm[axis] * scale;
            let (x, y) = (center(a), center(b));
            for (l, t, dx, dy) in [
                (0., y - 0.75, x - 5., 1.5),
                (x + 5., y - 0.75, iw - x - 5., 1.5),
                (x - 0.75, 0., 1.5, y - 5.),
                (x - 0.75, y + 5., 1.5, ih - y - 5.),
            ] {
                if dx > 0. && dy > 0. {
                    image = image.child(el().absolute(l, t).size(dx, dy).fill(ACCENT));
                }
            }
        }
        let mut panel = el()
            .size(w, h)
            .fill(Color::srgb(0))
            .radius(18.)
            .clip_rounded(18.)
            .on_magnify(|s: &mut AppState, e: rune::MagnifyEvent, tx: &mut Tx| {
                let v = &mut s.body.scans;
                let steps = crate::gesture::zoom_steps(&mut v.pinch, &e, 1.25);
                if steps != 0 {
                    v.magnify(steps);
                    tx.instant();
                }
                true
            })
            .on_wheel(move |s: &mut AppState, e: WheelEvent, tx: &mut Tx| {
                let v = &mut s.body.scans;
                // Fingers place the crosshair; the slider and arrows change slices.
                if e.touch {
                    return false;
                }
                if e.dy != 0. {
                    if e.mods.cmd || e.mods.ctrl {
                        v.magnify(e.dy.signum() as i8);
                    } else {
                        v.step(e.dy.signum());
                    }
                    tx.instant();
                }
                true
            })
            .child(image);
        for (label, (x, y)) in DIRECTIONS[plane].into_iter().zip([
            (16., h / 2.),
            (w - 16., h / 2.),
            (w / 2., 18.),
            (w / 2., h - 18.),
        ]) {
            panel = panel.child(
                el().absolute(x - 9., y - 9.)
                    .size(18., 18.)
                    .center()
                    .child(txt(label, 10.5, 700., Color::srgb(0xd0bb92))),
            );
        }
        if w >= 540. && h >= 260. {
            let other = if plane == 0 { 1 } else { 0 };
            let [u, v, _] = AXES[other];
            let factor = 78. / extent(u).max(extent(v));
            let (tw, th) = (extent(u) * factor, extent(v) * factor);
            let pos = (self.cursor[c] as f32 + 0.5) * study.mm[c] * factor;
            let line = if c == u {
                el().absolute(pos, 0.).size(1.5, th)
            } else {
                el().absolute(0., pos).size(tw, 1.5)
            };
            panel = panel.child(
                el().absolute(12., h - 96.)
                    .size(84., 84.)
                    .center()
                    .radius(10.)
                    .border(1., BORDER)
                    .fill(Color::srgb(0))
                    .role("button")
                    .label(PLANES[other])
                    .focusable(true)
                    .on_press(move |s: &mut AppState| s.body.scans.set_plane(other))
                    .child(
                        el().size(tw, th)
                            .pixels(&self.images[other])
                            .child(line.fill(GOLD)),
                    ),
            );
        }
        let zoom = |title, delta| {
            chip(title, false, move |s| s.body.scans.magnify(delta))
                .size(34., 34.)
                .px(0.)
        };
        let mut expand = el()
            .size(36., 34.)
            .radius(9.)
            .fill(PANEL)
            .border(1., BORDER_HI)
            .hover_fill(CARD_HI)
            .role("button")
            .focusable(true)
            .label(if self.expanded {
                "Restore viewer"
            } else {
                "Expand viewer"
            })
            .on_press(|s: &mut AppState| s.body.scans.expanded = !s.body.scans.expanded);
        for x in [10., 20.] {
            for y in [9., 19.] {
                let dx = if (x == 10.) == self.expanded { 4.5 } else { 0. };
                let dy = if (y == 9.) == self.expanded { 4.5 } else { 0. };
                expand = expand
                    .child(el().absolute(x + dx, y).size(1.5, 6.).fill(TEXT))
                    .child(el().absolute(x, y + dy).size(6., 1.5).fill(TEXT));
            }
        }
        panel.child(
            row()
                .absolute(w - 126., h - 45.)
                .gap(5.)
                .child(zoom("−", -1).label("Zoom out"))
                .child(zoom("+", 1).label("Zoom in"))
                .child(expand),
        )
    }

    fn controls(&self, w: f32, show_options: bool) -> El {
        let study = &STUDIES[self.study];
        let axis = AXES[self.plane][2];
        let selected = study
            .landmarks
            .iter()
            .find(|(_, p)| self.guides && *p == self.cursor);
        let query = self.search.text.trim().to_lowercase();
        let mut jumps = col().w(w);
        let mut found = 0;
        for (i, &(name, p)) in study.landmarks.iter().enumerate() {
            if !name.to_lowercase().contains(&query) {
                continue;
            }
            found += 1;
            let active = self.cursor == p && self.guides;
            let dot = [
                BLUE,
                PURPLE,
                GREEN,
                RED,
                AMBER,
                Color::srgb(0x66cfdc),
                Color::srgb(0xd38fde),
            ][i];
            jumps = jumps.child(
                row()
                    .w(w)
                    .h(34.)
                    .center_y()
                    .gap(9.)
                    .px(6.)
                    .radius(8.)
                    .fill(if active { CARD_HI } else { PANEL })
                    .hover_fill(CARD_HI)
                    .role("button")
                    .focusable(true)
                    .label(name)
                    .child(el().size(9., 9.).radius(5.).fill(dot))
                    .child(txt(name, 12., if active { 650. } else { 450. }, TEXT).grow(1.))
                    .child(txt(
                        format!("{}", p[axis] + 1),
                        11.,
                        550.,
                        if self.cursor[axis] == p[axis] {
                            GOLD
                        } else {
                            MUTED
                        },
                    ))
                    .on_press(move |s: &mut AppState| {
                        let v = &mut s.body.scans;
                        v.inspector = false;
                        v.focus = p;
                        v.locate(p);
                    }),
            );
        }
        if found == 0 {
            jumps = jumps.child(para("No matching landmarks.", 12., MUTED));
        }
        let (source, url, note) = if self.study == 0 {
            (
                "OASIS30ANTs · Avants & Tustison ↗",
                "https://www.templateflow.org/templates/OASIS30ANTs/",
                "Skull-stripped T1 average · 1 mm voxels. Fluid in the ventricles appears dark against bright white matter.",
            )
        } else {
            (
                "TotalSegmentator MRI · Wasserthal et al. ↗",
                "https://doi.org/10.5281/zenodo.22688334",
                if self.study == 1 {
                    "Abdominal MRI · 6 mm axial spacing. Compare the liver on the right with the spleen on the left."
                } else {
                    "Right hip and thigh MRI · 7 mm axial spacing. Follow the femoral head down to the shaft."
                },
            )
        };
        let link = |label: &'static str, url: &'static str| {
            txt(label, 11., 600., GOLD)
                .role("button")
                .focusable(true)
                .on_press(move |_: &mut AppState, tx: &mut Tx| {
                    let _ = tx.open_url(url);
                })
        };
        let mut controls=col().w(w).gap(12.)
            .child(col().w(w).padding(14.).gap(7.).fill(CARD).border(1.,BORDER).radius(14.)
                .child(section_title(selected.map_or("Choose a landmark",|(name,_)|*name)))
                .child(para("Drag to place the crosshair. Scroll or use ↑ ↓ to change slices. A, C and S switch planes. Use + and − to zoom.",12.,PANEL_TEXT)))
            .child(text_input(&self.search,style(12.,450.)).key("mr-search").label("Search MRI landmarks")
                .placeholder("Search for a landmark…",MUTED).single_line().size(w,40.).padding(10.)
                .radius(12.).fill(CARD).border(1.,BORDER_HI).color(TEXT)
                .on_edit(|s:&mut AppState|&mut s.body.scans.search))
            .child(row().w(w).px(6.).justify_between().child(eyebrow(format!("LANDMARKS  {found}"))).child(eyebrow("SLICE")))
            .child(jumps);
        if show_options {
            controls = controls.child(self.options());
        }
        controls
            .child(rule_line())
            .child(para(note,12.,PANEL_TEXT))
            .child(para("Approximate landmarks · R/L = right/left, A/P = front/back, S/I = superior/inferior.",11.,MUTED))
            .child(link(source,url))
            .child(link("Adapted under CC BY 4.0 ↗","https://creativecommons.org/licenses/by/4.0/"))
            .child(el().h(12.))
    }

    fn options(&self) -> El {
        row()
            .gap(6.)
            .child(chip("Crosshair", self.guides, |s| {
                s.body.scans.guides = !s.body.scans.guides
            }))
            .child(chip("High contrast", self.contrast, |s| {
                let v = &mut s.body.scans;
                v.contrast = !v.contrast;
                v.refresh();
            }))
    }

    fn scrubber(&self, w: f32) -> El {
        let axis = AXES[self.plane][2];
        let count = STUDIES[self.study].dims[axis];
        let index = self.cursor[axis];
        let caption = if w < 400. {
            format!("{} / {}", index + 1, count)
        } else {
            format!("{} · {} / {}", PLANES[self.plane], index + 1, count)
        };
        let step = |label, delta| {
            chip(label, false, move |s| s.body.scans.step(delta))
                .size(34., 32.)
                .px(0.)
        };
        let travel = (w - if w < 400. { 166. } else { 228. }).max(1.);
        let x = travel * index as f32 / (count - 1) as f32;
        let track = el()
            .key("mr-slice")
            .role("slider")
            .label("MRI slice")
            .focusable(true)
            .range_value((index + 1) as f64, 1., count as f64)
            .range_step(1.)
            .a11y_value(caption.clone())
            .size(travel + 16., 34.)
            .on_step(|s: &mut AppState, n: i32, tx| {
                s.body.scans.step(n as f32);
                tx.instant();
            })
            .on_set_value(move |s: &mut AppState, n: f64, _| {
                s.body.scans.slice(axis, n as f32 - 1.)
            })
            .on_drag(move |s: &mut AppState, d: &mut Drag, tx: &mut Tx| {
                if d.phase != Phase::Up {
                    s.body
                        .scans
                        .slice(axis, (d.x - 8.) / travel * (count - 1) as f32);
                    tx.instant();
                }
            })
            .child(el().absolute(8., 16.).size(travel, 2.).fill(BORDER_HI))
            .child(
                el().absolute(8., 16.)
                    .size(x, 2.)
                    .fill(Color::srgb(0xd0bb92)),
            )
            .child(
                el().absolute(x, 9.)
                    .size(16., 16.)
                    .radius(8.)
                    .fill(Color::srgb(0xd0bb92)),
            );
        row()
            .w(w)
            .h(42.)
            .center_y()
            .justify_between()
            .child(step("‹", -1.).label("Previous slice"))
            .child(track)
            .child(step("›", 1.).label("Next slice"))
            .child(txt(caption, 10.5, 550., MUTED))
    }

    fn header(&self, w: f32, phone: bool, short: bool) -> (El, f32) {
        let study = &STUDIES[self.study];
        let inline = !phone && w >= 770.;
        let compact = short && w >= 590.;
        let stacked = w < 480.;
        let height = if compact {
            48.
        } else if inline {
            84.
        } else if stacked {
            146.
        } else {
            110.
        };
        let mut head = el().size(w, height);
        if !compact {
            head = head
                .child(
                    eyebrow(
                        ["T1 · 1 MM", "AXIAL SPACING · 6 MM", "AXIAL SPACING · 7 MM"][self.study],
                    )
                    .absolute(3., 4.),
                )
                .child(
                    txt(
                        format!("{} MRI", study.name),
                        if inline { 31. } else { 22. },
                        750.,
                        TEXT,
                    )
                    .absolute(3., 22.),
                );
        }
        if phone {
            head = head.child(
                chip(
                    if self.inspector {
                        "Show scan"
                    } else {
                        "Landmarks"
                    },
                    self.inspector,
                    |s| s.body.scans.inspector = !s.body.scans.inspector,
                )
                .absolute(w - 100., if compact { 4. } else { 14. })
                .w(100.),
            );
        }
        let group = || {
            row()
                .gap(CONTROL_GAP)
                .padding(3.)
                .radius(20.)
                .fill(PANEL)
                .border(1., BORDER)
                .center_y()
        };
        let mut studies = group();
        let mut planes = group();
        let tab = |label, active, action: Box<dyn Fn(&mut AppState)>| {
            chip(label, active, action)
                .h(31.)
                .px(0.)
                .w(if stacked { (w - 8. - 2.*CONTROL_GAP) / 3. } else { 70. })
                .fill(if active { TEXT } else { PANEL })
                .border(0., PANEL)
        };
        for (i, item) in STUDIES.iter().enumerate() {
            studies = studies.child(tab(
                item.name,
                self.study == i,
                Box::new(move |s| s.body.scans.select(i, None)),
            ));
        }
        for (i, name) in PLANES.into_iter().enumerate() {
            planes = planes.child(tab(
                name,
                self.plane == i,
                Box::new(move |s| s.body.scans.set_plane(i)),
            ));
        }
        let options = w >= OPTIONS_WIDTH;
        let right = if options {
            w - 236.
        } else if compact && phone {
            w - 110.
        } else {
            w
        };
        if options {
            head = head.child(
                self.options()
                    .absolute(right + 10., if compact { 4. } else { 36. }),
            );
        }
        let y = if compact {
            0.
        } else if inline {
            33.
        } else {
            58.
        };
        head = head
            .child(studies.absolute(if inline { right - 470. } else { 0. }, y))
            .child(planes.absolute(
                if stacked { 0. } else { right - 230. },
                if stacked { y + 42. } else { y },
            ));
        (head, height)
    }
}

fn enter(s: &mut AppState, study: usize, landmark: Option<usize>) {
    let b = &mut s.body;
    b.resources = false;
    b.listing = false;
    b.question = None;
    b.phone = Default::default();
    b.scans.active = true;
    b.scans.select(study, landmark);
}

pub(super) fn open(s: &mut AppState) {
    enter(s, 0, None);
}

pub(super) fn find(query: &str) -> Vec<(&'static str, usize, usize)> {
    let query = query.trim().to_lowercase();
    let mut hits = Vec::new();
    for (i, study) in STUDIES.iter().enumerate() {
        for (j, &(name, _)) in study.landmarks.iter().enumerate() {
            if name.to_lowercase().contains(&query) {
                hits.push((name, i, j));
            }
        }
    }
    hits
}

pub(super) fn jump(s: &mut AppState, study: usize, landmark: usize) {
    if STUDIES
        .get(study)
        .is_some_and(|v| landmark < v.landmarks.len())
    {
        enter(s, study, Some(landmark));
    }
}

pub(super) fn key(b: &mut Body, k: &Key) -> bool {
    let v = &mut b.scans;
    if !v.active {
        return false;
    }
    match k {
        Key::Escape if v.expanded => v.expanded = false,
        Key::Escape if v.inspector => v.inspector = false,
        Key::Left | Key::Up => v.step(-1.),
        Key::Right | Key::Down => v.step(1.),
        Key::Text(t) => match t.to_ascii_lowercase().as_str() {
            "a" => v.set_plane(0),
            "c" => v.set_plane(1),
            "s" => v.set_plane(2),
            "+" | "=" => v.magnify(1),
            "-" => v.magnify(-1),
            "0" => v.zoom = 0,
            "f" => {
                v.expanded = !v.expanded;
                v.inspector = false;
            }
            _ => return false,
        },
        _ => return false,
    }
    true
}

pub(super) fn view(s: &AppState, w: f32, h: f32) -> El {
    let v = &s.body.scans;
    let phone = w < 820.;
    let pad = if v.expanded {
        4.
    } else if phone {
        10.
    } else {
        20.
    };
    let side = if phone || v.expanded {
        0.
    } else {
        (w * 0.23).clamp(280., 340.)
    };
    let width = w - 2. * pad - side - if side > 0. { 16. } else { 0. };
    let mut root = el().size(w, h).fill(BG);
    let top = if v.expanded {
        4.
    } else {
        let (header, height) = v.header(width, phone, h < 340.);
        root = root.child(header.absolute(pad, 4.));
        height + 4.
    };
    let show_inspector = phone && v.inspector && !v.expanded;
    if side > 0. || show_inspector {
        let (x, y, iw) = if phone {
            (pad, top, width)
        } else {
            (w - pad - side, 4., side)
        };
        let ih = (h - y - 10.).max(1.);
        root = root.child(
            el().absolute(x, y)
                .size(iw, ih)
                .fill(PANEL)
                .radius(18.)
                .border(1., BORDER)
                .clip_rounded(18.)
                .child(scrollable(
                    "mr-side".into(),
                    col()
                        .size(iw, ih)
                        .padding(14.)
                        .scroll(ScrollSpec {
                            stick_bottom: false,
                        })
                        .child(v.controls(iw - 30., width < OPTIONS_WIDTH)),
                )),
        );
        if show_inspector {
            return root;
        }
    }
    let height = (h - top - 48.).max(64.);
    if let Some(asset) = &v.pending {
        return root.child(
            el().absolute(pad, top)
                .size(width, height)
                .child(asset.loading(
                    STUDIES[v.study].name,
                    |s| s.body.scans.load(),
                    |s| {
                        s.body.scans.active = false;
                        s.body.left = true;
                    },
                )),
        );
    }
    root.child(v.panel(width, height).absolute(pad, top))
        .child(v.scrubber(width).absolute(pad, top + height))
}
