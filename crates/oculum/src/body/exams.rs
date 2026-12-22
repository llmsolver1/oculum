//! Native-plane teaching acquisitions from Open Knee(s), see scripts/import-studies.ts.
use super::learning::prompt;
use crate::{eye::mri::cache::Asset, state::AppState, theme::*};
use oculum_content::{Content, Text, catalogue, derive};
use rune::{Color, Drag, El, MagnifyEvent, Phase, Pixels, Tx, WheelEvent, col, el, row};
use std::rc::Rc;

/// The exam this view shows.
const EXAM: &str = "knee-mri";
/// The series in `Exams::plane` order, as the pack names them.
const PLANE_KEYS: [&str; 3] = ["axial", "coronal", "sagittal"];
const SIDE: usize = 480;
const COUNT: usize = 35;
const MID: usize = COUNT / 2;

/// A teaching exam as written in the `learning` pack (section `learning_exams`).
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub(super) struct ExamDef {
    pub key: String,
    /// Modality badge beside the title.
    pub badge: Text,
    pub title: Text,
    /// Title on narrow screens.
    pub short: Text,
    pub subtitle: Text,
    /// Heading of the source sheet.
    pub specimen: Text,
    pub acquisition: Text,
    pub planes: Vec<ExamPlaneDef>,
    /// Source and licence links on the source sheet.
    pub links: Vec<LinkDef>,
}

impl Content for ExamDef {
    const SECTION: &'static str = "learning_exams";
    fn key(&self) -> &str {
        &self.key
    }
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub(super) struct ExamPlaneDef {
    /// One of [`PLANE_KEYS`], which name the series files.
    pub key: String,
    pub name: Text,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub(super) struct LinkDef {
    pub label: Text,
    pub url: String,
}

/// The exam's text from the `learning` pack. Missing text is empty (and a test fails).
struct Exam {
    badge: &'static str,
    title: &'static str,
    short: &'static str,
    subtitle: &'static str,
    specimen: &'static str,
    acquisition: &'static str,
    planes: [&'static str; 3],
    /// (label, url)
    links: Vec<(&'static str, &'static str)>,
}

fn exam() -> &'static Exam {
    derive(|reg| {
        let def = catalogue::<ExamDef>().get(EXAM);
        let text =
            |field: fn(&'static ExamDef) -> &'static Text| def.map_or("", |d| reg.text(field(d)));
        Exam {
            badge: text(|d| &d.badge),
            title: def.map_or(EXAM, |d| reg.text(&d.title)),
            short: def.map_or(EXAM, |d| reg.text(&d.short)),
            subtitle: text(|d| &d.subtitle),
            specimen: text(|d| &d.specimen),
            acquisition: text(|d| &d.acquisition),
            planes: PLANE_KEYS.map(|key| {
                def.and_then(|d| d.planes.iter().find(|p| p.key == key))
                    .map_or(key, |p| reg.text(&p.name))
            }),
            links: def.map_or(Vec::new(), |d| {
                d.links
                    .iter()
                    .filter(|l| l.url.starts_with("https://"))
                    .map(|l| (reg.text(&l.label), l.url.as_str()))
                    .collect()
            }),
        }
    })
}

#[derive(Default)]
pub(super) struct Exams {
    series: [Option<Rc<Asset<Vec<u8>>>>; 3],
    pending: Option<Rc<Asset<Vec<u8>>>>,
    plane: usize,
    slices: [usize; 3],
    image: Pixels,
    zoom: i8,
    contrast: i8,
    expanded: bool,
    sources: bool,
    drag: Option<bool>,
    pinch: f32,
}

pub(super) fn open(s: &mut AppState) {
    let v = &mut s.body.exams;
    v.expanded = false;
    v.select(0);
    v.reset();
}

impl Exams {
    fn select(&mut self, plane: usize) {
        self.plane = plane;
        self.sources = false;
        let asset = Asset::request(
            &mut self.series[plane],
            #[cfg(all(target_arch = "wasm32", not(test)))]
            [
                "anatomy/exams/axial.bin",
                "anatomy/exams/coronal.bin",
                "anatomy/exams/sagittal.bin",
            ][plane],
            #[cfg(any(not(target_arch = "wasm32"), test))]
            match plane {
                0 => include_bytes!("../../../../apps/web/anatomy/exams/axial.bin"),
                1 => include_bytes!("../../../../apps/web/anatomy/exams/coronal.bin"),
                _ => include_bytes!("../../../../apps/web/anatomy/exams/sagittal.bin"),
            },
            |bytes| (bytes.len() == SIDE * SIDE * COUNT).then_some(bytes),
        );
        self.pending = asset.ready().is_none().then_some(asset);
        self.refresh();
    }

    fn reset(&mut self) {
        self.zoom = 0;
        self.contrast = 0;
        self.slices = [MID; 3];
        self.refresh();
    }

    fn slice(&self) -> usize {
        self.slices[self.plane]
    }

    fn seek(&mut self, n: f32) {
        let next = (n.round() as usize).min(COUNT - 1);
        if self.slice() != next {
            self.slices[self.plane] = next;
            self.refresh();
        }
    }

    fn magnify(&mut self, delta: i8) {
        self.zoom = (self.zoom + delta).clamp(-4, 8);
    }

    fn refresh(&self) {
        let Some(data) = self.series[self.plane].as_ref().and_then(|a| a.ready()) else {
            return;
        };
        let offset = self.slice() * SIDE * SIDE;
        let gain = 1.12_f32.powi(self.contrast.into());
        let lut: [_; 256] = std::array::from_fn(|i| {
            let g = ((i as f32 - 60.) * gain + 60.).round() as u8;
            [g, g, g, 255]
        });
        let mut pixels = Vec::with_capacity(SIDE * SIDE * 4);
        for &v in &data[offset..offset + SIDE * SIDE] {
            pixels.extend_from_slice(&lut[v as usize]);
        }
        self.image.set(SIDE as u32, SIDE as u32, pixels);
    }

    fn header(&self, w: f32) -> El {
        let compact = w < 420.;
        let mut header = row().size(w, 42.).center_y().gap(8.);
        if !compact {
            header = header.child(
                el().size(36., 21.)
                    .center()
                    .radius(5.)
                    .border(1., sand().alpha(0.45))
                    .child(txt(exam().badge, 10., 700., sand())),
            );
        }
        header = header.child(
            txt(
                if compact { exam().short } else { exam().title },
                17.,
                700.,
                TEXT,
            )
            .grow(1.),
        );
        if w > 560. {
            header = header.child(txt(exam().subtitle, 12., 500., MUTED));
        }
        let mut planes = row().padding(4.).radius(22.).fill(PANEL).border(1., BORDER);
        for (i, name) in exam().planes.into_iter().enumerate() {
            let active = self.plane == i;
            planes = planes.child(
                el().h(34.)
                    .px(if compact { 8. } else { 13. })
                    .radius(17.)
                    .center()
                    .role("button")
                    .label(name)
                    .focusable(true)
                    .fill(if active { Color::srgb(0xededed) } else { PANEL })
                    .hover_fill(if active { TEXT } else { CARD_HI })
                    .child(txt(name, 12., 550., if active { BG } else { MUTED }))
                    .on_press(move |s: &mut AppState| s.body.exams.select(i)),
            );
        }
        header.child(planes)
    }

    fn stage(&self, w: f32, h: f32) -> El {
        let size = w.min(h) * 1.2_f32.powi(self.zoom.into());
        let tools = row()
            .absolute(w - 172., h - 52.)
            .gap(6.)
            .center_y()
            .child(control("−", "Zoom out", |v| v.magnify(-1)))
            .child(control("+", "Zoom in", |v| v.magnify(1)))
            .child(control("↺", "Reset view", Self::reset))
            .child(
                control(
                    if self.expanded { "↙" } else { "↗" },
                    "Toggle expanded view",
                    |v| v.expanded = !v.expanded,
                )
                .size(44., 44.)
                .radius(9.),
            );
        el().size(w, h)
            .fill(Color::srgb(0))
            .radius(20.)
            .clip_rounded(20.)
            .child(
                el().absolute((w - size) / 2., (h - size) / 2.)
                    .size(size, size)
                    .pixels(&self.image),
            )
            .child(
                el().absolute(0., 0.)
                    .size(w, h)
                    .on_magnify(|s: &mut AppState, e: MagnifyEvent, tx: &mut Tx| {
                        let v = &mut s.body.exams;
                        let steps = crate::gesture::zoom_steps(&mut v.pinch, &e, 1.2);
                        if steps != 0 {
                            v.magnify(steps);
                            tx.instant();
                        }
                        true
                    })
                    .on_wheel(|s: &mut AppState, e: WheelEvent, tx: &mut Tx| {
                        let v = &mut s.body.exams;
                        // One-finger vertical drags already move through slices.
                        if e.touch {
                            return false;
                        }
                        if e.dy != 0. {
                            if e.mods.ctrl || e.mods.cmd {
                                v.magnify(e.dy.signum() as i8);
                            } else {
                                v.seek(v.slice() as f32 - e.dy.signum());
                            }
                            tx.instant();
                        }
                        true
                    })
                    .on_drag(|s: &mut AppState, d: &mut Drag, tx: &mut Tx| {
                        let v = &mut s.body.exams;
                        if d.phase == Phase::Down {
                            v.drag = None;
                            return;
                        }
                        if d.phase == Phase::Up {
                            if d.cancelled() {
                                match v.drag {
                                    Some(true) => {
                                        v.contrast = d.data.round() as i8;
                                        v.refresh();
                                    }
                                    Some(false) => v.seek(d.data),
                                    None => {}
                                }
                                tx.instant();
                            }
                            return;
                        }
                        if v.drag.is_none() && d.dx.abs().max(d.dy.abs()) >= 4. {
                            let horizontal = d.dx.abs() > d.dy.abs();
                            v.drag = Some(horizontal);
                            d.data = if horizontal {
                                v.contrast as f32
                            } else {
                                v.slice() as f32
                            };
                        }
                        match v.drag {
                            Some(true) => {
                                let next = (d.data + d.dx / 12.).round().clamp(-6., 10.) as i8;
                                if next != v.contrast {
                                    v.contrast = next;
                                    v.refresh();
                                }
                            }
                            Some(false) => v.seek(d.data + d.dy / 9.),
                            None => return,
                        }
                        tx.instant();
                    }),
            )
            .child(tools)
    }

    fn scrubber(&self, w: f32) -> El {
        let track = (w - 192.).max(1.);
        let x = track * self.slice() as f32 / (COUNT - 1) as f32;
        row()
            .size(w, 34.)
            .center_y()
            .gap(10.)
            .child(control("‹", "Previous slice", |v| {
                v.seek(v.slice() as f32 - 1.)
            }))
            .child(
                el().size(track, 34.)
                    .role("slider")
                    .label("MRI slice")
                    .range_value((self.slice() + 1) as f64, 1., COUNT as f64)
                    .range_step(1.)
                    .focusable(true)
                    .on_step(|s: &mut AppState, steps: i32, tx| {
                        let v = &mut s.body.exams;
                        v.seek(v.slice() as f32 + steps as f32);
                        tx.instant();
                    })
                    .on_set_value(|s: &mut AppState, n: f64, _| s.body.exams.seek(n as f32 - 1.))
                    .child(
                        el().absolute(0., 15.5)
                            .size(track, 3.)
                            .radius(2.)
                            .fill(BORDER_HI),
                    )
                    .child(el().absolute(0., 15.5).size(x, 3.).radius(2.).fill(sand()))
                    .child(
                        el().absolute(x - 7.5, 9.5)
                            .size(15., 15.)
                            .radius(8.)
                            .fill(sand()),
                    )
                    .on_drag(|s: &mut AppState, d: &mut Drag, tx: &mut Tx| {
                        s.body.exams.seek(d.x / d.w * (COUNT - 1) as f32);
                        tx.instant();
                    }),
            )
            .child(control("›", "Next slice", |v| {
                v.seek(v.slice() as f32 + 1.)
            }))
            .child(txt(
                format!(
                    "{} · {} / {COUNT}",
                    exam().planes[self.plane],
                    self.slice() + 1
                ),
                11.5,
                500.,
                MUTED,
            ))
    }
}

fn sand() -> Color {
    Color::srgb(0xceba96)
}

fn control(glyph: &'static str, label: &'static str, f: fn(&mut Exams)) -> El {
    el().size(34., 31.)
        .radius(16.)
        .center()
        .fill(PANEL)
        .border(1., BORDER)
        .hover_fill(CARD_HI)
        .role("button")
        .focusable(true)
        .label(label)
        .child(txt(glyph, 17., 600., TEXT))
        .on_press(move |s: &mut AppState| f(&mut s.body.exams))
}

fn credits(w: f32, h: f32) -> El {
    let link = |label: &'static str, url: &'static str| {
        txt(label, 12., 600., sand())
            .role("button")
            .focusable(true)
            .on_press(move |_: &mut AppState, tx: &mut Tx| {
                let _ = tx.open_url(url);
            })
    };
    let e = exam();
    e.links
        .iter()
        .fold(
            col()
                .size(w, h)
                .center()
                .gap(12.)
                .fill(PANEL)
                .radius(20.)
                .child(section_title(e.specimen))
                .child(txt(e.acquisition, 12., 500., MUTED)),
            |sheet, &(label, url)| sheet.child(link(label, url)),
        )
        .child(super::chip("Show MRI", true, |s| {
            let v = &mut s.body.exams;
            v.select(v.plane);
        }))
}

pub(super) fn view(s: &AppState, w: f32, h: f32) -> El {
    let v = &s.body.exams;
    let width = if v.expanded {
        w - 8.
    } else {
        (w - 24.).min(1050.)
    };
    let left = (w - width) / 2.;
    let mut root = el().size(w, h).fill(BG);
    let top = if v.expanded {
        4.
    } else {
        root = root.child(v.header(width).absolute(left, 4.));
        52.
    };
    let height = (h - top - if v.expanded { 40. } else { 78. }).max(60.);
    let panel = el().absolute(left, top).size(width, height);
    if v.sources {
        return root.child(panel.child(credits(width, height)));
    }
    if let Some(asset) = &v.pending {
        return root.child(panel.child(asset.loading(
            prompt("exam-loading"),
            |s| {
                let v = &mut s.body.exams;
                v.select(v.plane);
            },
            |s| s.body.exams.sources = true,
        )));
    }
    root = root
        .child(panel.child(v.stage(width, height)))
        .child(v.scrubber(width).absolute(left, top + height + 3.));
    if !v.expanded {
        let hint = if width < 550. {
            prompt("exam-hint-compact")
        } else {
            prompt("exam-hint")
        };
        root = root
            .child(
                el().absolute(left, top + height + 37.)
                    .size(width, 18.)
                    .center()
                    .child(txt(hint, 11., 450., MUTED)),
            )
            .child(
                txt(prompt("exam-source"), 11., 550., MUTED)
                    .absolute(w - 106., h - 23.)
                    .role("button")
                    .focusable(true)
                    .on_press(|s: &mut AppState| s.body.exams.sources = true),
            );
    }
    root
}

#[test]
fn exam_series_and_sources_resolve() {
    let defs = catalogue::<ExamDef>();
    assert!(defs.errors().is_empty(), "{:?}", defs.errors());
    let d = defs.get(EXAM).unwrap();
    assert_eq!(
        d.planes.iter().map(|p| p.key.as_str()).collect::<Vec<_>>(),
        PLANE_KEYS
    );
    assert_eq!(exam().planes, ["Axial", "Coronal", "Sagittal"]);
    assert_eq!(exam().links.len(), 2);
    assert!(
        exam()
            .links
            .iter()
            .all(|(label, url)| !label.is_empty() && url.starts_with("https://"))
    );
}
