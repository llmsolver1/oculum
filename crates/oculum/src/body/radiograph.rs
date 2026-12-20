//! Teaching films. Sources and processing: apps/web/anatomy/radiograph/README.md.
mod collection;
use super::{AppState, Pixels, chip};
use crate::theme::*;
use collection::{FILMS, Film};
use rune::{El, LiveText, ScrollSpec, TextEdit, Tx, col, el, row, text_input};
use std::{
    cell::{Cell, OnceCell},
    rc::Rc,
};

const H: usize = 876;

// Coordinates in the exported film, measured from its upper left.
const POINTS: &[(&str, f32, f32, &str)] = &[
    (
        "Trachea",
        522.,
        137.,
        "Trace the dark column of air down the midline, in front of the spine.",
    ),
    (
        "Right clavicle",
        310.,
        162.,
        "Follow this bright bone from the shoulder toward the sternum. It crosses the upper lung field.",
    ),
    (
        "Right lung",
        292.,
        354.,
        "Air makes the lung look dark. The branching white lines are mostly blood vessels.",
    ),
    (
        "Left lung",
        794.,
        412.,
        "Compare the two lung fields. Part of the left lung lies behind the heart in this view.",
    ),
    (
        "Aortic knob",
        628.,
        325.,
        "The aortic arch forms this rounded contour above the left hilum.",
    ),
    (
        "Right hilum",
        397.,
        487.,
        "Follow the pulmonary vessels inward to the lung root. The right hilum usually sits lower than the left.",
    ),
    (
        "Left heart border",
        742.,
        645.,
        "The left ventricle forms most of the lower left edge of the cardiac silhouette.",
    ),
    (
        "Right diaphragm",
        303.,
        722.,
        "Trace the dome above the liver. It sits higher than the left dome on this film.",
    ),
    (
        "Right costophrenic angle",
        84.,
        843.,
        "Follow the diaphragm outward to the sharp corner where it meets the chest wall.",
    ),
];

pub(super) struct Radiograph {
    pub active: bool,
    frame: Rc<Frame>,
    reveal: bool,
    selected: usize,
    search: TextEdit,
    numbered: bool,
    quiz: bool,
}

impl Default for Radiograph {
    fn default() -> Self {
        Self {
            active: false,
            frame: Frame::new(&FILMS[0]),
            reveal: true,
            selected: 0,
            search: TextEdit::new(""),
            numbered: false,
            quiz: false,
        }
    }
}

// A load owns its pixels and window, so a late response can never replace a
// newer projection. Pixels and LiveText wake Rune directly on completion.
struct Frame {
    film: &'static Film,
    started: Cell<bool>,
    samples: OnceCell<Vec<u8>>,
    image: Pixels,
    status: LiveText,
    level: Cell<i32>,
    contrast: Cell<i32>,
}

impl Frame {
    fn new(film: &'static Film) -> Rc<Self> {
        Rc::new(Self {
            film,
            started: Cell::new(false),
            samples: OnceCell::new(),
            image: Pixels::new(),
            status: LiveText::new("Loading film…"),
            level: Cell::new(128),
            contrast: Cell::new(100),
        })
    }

    fn load(self: &Rc<Self>) {
        if self.started.replace(true) {
            return;
        }
        let film = self.film;
        #[cfg(target_arch = "wasm32")]
        {
            let target = Rc::downgrade(self);
            wasm_bindgen_futures::spawn_local(async move {
                let result = fetch(film.file).await.ok();
                if let Some(frame) = target.upgrade() {
                    frame.finish(result);
                }
            });
        }
        #[cfg(not(target_arch = "wasm32"))]
        self.finish(
            std::fs::read(format!(
                "{}/../../apps/web/anatomy/radiograph/{}.gray",
                env!("CARGO_MANIFEST_DIR"),
                film.file
            ))
            .ok(),
        );
    }

    fn finish(&self, bytes: Option<Vec<u8>>) {
        if let Some(data) = bytes.filter(|v| v.len() == self.film.width * self.film.height) {
            let _ = self.samples.set(data);
            self.refresh();
        } else {
            self.status.set("Unavailable · reselect view to retry");
        }
    }

    fn refresh(&self) {
        let Some(samples) = self.samples.get() else {
            return;
        };
        let (level, contrast) = (self.level.get(), self.contrast.get());
        let lut: [u8; 256] = std::array::from_fn(|i| {
            (128 + (i as i32 - level) * contrast / 100).clamp(0, 255) as u8
        });
        let mut rgba = Vec::with_capacity(samples.len() * 4);
        for &sample in samples.iter() {
            let g = lut[sample as usize];
            rgba.extend_from_slice(&[g, g, g, 255]);
        }
        self.image
            .set(self.film.width as u32, self.film.height as u32, rgba);
        self.status.set("");
    }
}

#[cfg(target_arch = "wasm32")]
async fn fetch(file: &str) -> Result<Vec<u8>, wasm_bindgen::JsValue> {
    use wasm_bindgen::JsCast;
    use wasm_bindgen_futures::JsFuture;
    let url = format!("anatomy/radiograph/{file}.gray");
    let response = JsFuture::from(web_sys::window().unwrap().fetch_with_str(&url))
        .await?
        .dyn_into::<web_sys::Response>()?;
    if !response.ok() {
        return Err("Film unavailable".into());
    }
    let buffer = JsFuture::from(response.array_buffer()?).await?;
    Ok(js_sys::Uint8Array::new(&buffer).to_vec())
}

impl Radiograph {
    fn select(&mut self, film: &'static Film) {
        self.frame = Frame::new(film);
        self.frame.load();
        self.selected = 0;
        self.reveal = !self.quiz;
        self.search = TextEdit::new("");
    }

    fn film(&self, w: f32, h: f32) -> El {
        let f = self.frame.film;
        let (fw, fh) = (f.width as f32, f.height as f32);
        let fit = (w / fw).min(h / fh);
        let (iw, ih) = (fw * fit, fh * fit);
        let scale = ih / if f.file == "chest" { H as f32 } else { 400. };
        let mut film = el()
            .absolute((w - iw) / 2., (h - ih) / 2.)
            .size(iw, ih)
            .child(el().absolute(0., 0.).size(iw, ih).pixels(&self.frame.image));
        if f.file == "chest" {
            for (side, x) in [("R", 5.), ("L", iw - 31.)] {
                film = film.child(
                    el().absolute(x, 5.)
                        .size(26., 26.)
                        .center()
                        .fill(BG)
                        .radius(4.)
                        .child(txt(side, 13., 700., TEXT)),
                );
            }
        }
        if self.reveal {
            let d = if self.numbered { 20. } else { 9. };
            for (i, &(name, x, y, _)) in f.points.iter().enumerate() {
                let active = self.selected == i;
                let mut dot = el()
                    .size(d, d)
                    .radius(d / 2.)
                    .center()
                    .fill(if active { GOLD } else { marker_color(name) })
                    .border(1., BG);
                if self.numbered {
                    dot = dot.child(txt((i + 1).to_string(), 10., 700., BG));
                }
                film = film.child(
                    el().absolute(x * scale - 12., y * scale - 12.)
                        .size(24., 24.)
                        .center()
                        .child(dot)
                        .role("button")
                        .label(name)
                        .focusable(true)
                        .on_press(move |s: &mut AppState| {
                            let r = &mut s.body.radiograph;
                            r.selected = i;
                            r.search = TextEdit::new(name);
                        }),
                );
            }
        }
        el().size(w, h)
            .center()
            .child(
                txt("Unavailable · reselect view to retry", 12., 600., TEXT)
                    .live_text(&self.frame.status),
            )
            .child(film)
    }

    fn inspector(&self, w: f32, h: f32) -> El {
        let f = self.frame.film;
        let inner = w - 28.;
        let mut regions = tabs();
        for group in FILMS.chunk_by(|a, b| a.region == b.region) {
            let film = &group[0];
            regions = regions.child(tab(film.region, film.region == f.region, move |s| {
                s.body.radiograph.select(film)
            }));
        }
        let title = match f.file {
            "chest" => "Chest radiograph, posteroanterior view".to_owned(),
            "flexion" | "extension" => format!("Cervical spine, {}", f.projection.to_lowercase()),
            "lumbar" => "Lumbar spine, lateral view".to_owned(),
            _ => format!("{} radiograph, {} view", f.region, f.projection),
        };
        let mut header = col().w(inner).gap(8.).child(regions);
        let mut header_h = 56.;
        if h >= 300. {
            header = header.child(txt(title, 16., 650., TEXT).w(inner).wrap());
            header_h += 56.;
        }
        if !self.quiz && h >= 160. {
            let mut search = row().w(inner).gap(4.).center_y().child(
                text_input(&self.search, style(11.5, 450.))
                    .key("xr-search")
                    .label("Search landmarks")
                    .placeholder(format!("Search {} landmarks", f.points.len()), MUTED)
                    .single_line()
                    .grow(1.)
                    .min_w(0.)
                    .h(34.)
                    .padding(8.)
                    .radius(9.)
                    .fill(INSET)
                    .border(1., BORDER)
                    .color(TEXT)
                    .on_edit(|s: &mut AppState| &mut s.body.radiograph.search),
            );
            if !self.search.text.is_empty() {
                search = search.child(tab("Clear", false, |s| {
                    s.body.radiograph.search = TextEdit::new("")
                }));
            }
            header = header.child(search);
            header_h += 42.;
        }
        el().size(w, h)
            .fill(PANEL)
            .radius(17.)
            .border(1., BORDER)
            .child(header.absolute(12., 9.))
            .child(scrollable(
                format!("xr-{}-{}-{}", f.file, self.quiz, self.search.text),
                col()
                    .absolute(12., header_h)
                    .size(w - 14., (h - header_h - 6.).max(1.))
                    .scroll(ScrollSpec {
                        stick_bottom: false,
                    })
                    .child(self.controls(inner)),
            ))
    }

    fn controls(&self, w: f32) -> El {
        let frame = &self.frame;
        let f = frame.film;
        let mut panel = col().w(w).gap(9.);
        if self.quiz {
            let (name, _, _, tip) = f.points[self.selected];
            panel = panel
                .child(lead(format!(
                    "Find the {} on the film.",
                    name.to_lowercase()
                )))
                .child(chip(
                    if self.reveal {
                        "Next landmark"
                    } else {
                        "Reveal landmark"
                    },
                    true,
                    |s| {
                        let r = &mut s.body.radiograph;
                        if r.reveal {
                            r.selected = (r.selected + 1) % r.frame.film.points.len();
                        }
                        r.reveal = !r.reveal;
                    },
                ));
            if self.reveal {
                panel = panel.child(lead(tip));
            }
        } else {
            let query = self.search.text.trim().to_lowercase();
            let mut any = false;
            for (i, &(name, _, _, tip)) in f.points.iter().enumerate() {
                if !name.to_lowercase().contains(&query) {
                    continue;
                }
                any = true;
                let active = i == self.selected;
                panel = panel.child(rule_line()).child(
                    row()
                        .w(w)
                        .gap(8.)
                        .radius(6.)
                        .hover_fill(CARD)
                        .child(
                            el().size(25., 20.)
                                .center()
                                .radius(5.)
                                .fill(if active { GOLD } else { CARD_HI })
                                .child(txt(
                                    (i + 1).to_string(),
                                    11.,
                                    650.,
                                    if active { BG } else { TEXT },
                                )),
                        )
                        .child(
                            col()
                                .w(w - 49.)
                                .gap(2.)
                                .child(txt(name, 12.5, 650., TEXT).wrap().w_full())
                                .child(para(tip, 12., MUTED)),
                        )
                        .child(el().size(8., 8.).radius(4.).fill(marker_color(name)))
                        .role("button")
                        .label(format!("Show {name}"))
                        .focusable(true)
                        .on_press(move |s: &mut AppState| {
                            let r = &mut s.body.radiograph;
                            r.selected = i;
                            r.reveal = true;
                        }),
                );
            }
            if !any {
                panel = panel.child(lead("No matching landmarks."));
            }
        }
        panel
            .child(rule_line())
            .child(
                row()
                    .w(w)
                    .center_y()
                    .justify_between()
                    .child(eyebrow("DISPLAY WINDOW"))
                    .child(chip("Reset", false, |s| {
                        let r = &s.body.radiograph.frame;
                        r.level.set(128);
                        r.contrast.set(100);
                        r.refresh();
                    })),
            )
            .child(stepped_slider(
                "xr-level",
                "Level",
                frame.level.get() as f32,
                0.,
                255.,
                frame.level.get().to_string(),
                w,
                1.,
                |s| s.body.radiograph.frame.level.get() as f32,
                |s, n| {
                    let r = &s.body.radiograph.frame;
                    r.level.set(n.round() as i32);
                    r.refresh();
                },
            ))
            .child(stepped_slider(
                "xr-contrast",
                "Contrast",
                frame.contrast.get() as f32,
                25.,
                300.,
                format!("{}%", frame.contrast.get()),
                w,
                1.,
                |s| s.body.radiograph.frame.contrast.get() as f32,
                |s, n| {
                    let r = &s.body.radiograph.frame;
                    r.contrast.set(n.round() as i32);
                    r.refresh();
                },
            ))
            .child(rule_line())
            .child(note(f.orientation, MUTED))
            .child(
                txt(format!("{} ↗", f.credit), 11., 600., GOLD)
                    .role("button")
                    .focusable(true)
                    .on_press(move |_: &mut AppState, tx: &mut Tx| {
                        let _ = tx.open_url(&format!(
                            "https://commons.wikimedia.org/wiki/File:{}",
                            f.source
                        ));
                    }),
            )
            .child(el().h(12.))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::Runtime;

    fn exercise<const W: usize, const H: usize>() {
        let mut state = AppState::new();
        assert!(!state.body.radiograph.frame.started.get());
        open(&mut state);
        assert_eq!(state.body.radiograph.frame.image.size(), (1080, 876));
        let mut rt = Runtime::new(
            state,
            |s, _| view(s, W as f32, H as f32),
            (W as f32, H as f32),
            rune::Env::new(true, 2.),
        );
        rt.frame(1. / 60.);
        for film in FILMS {
            rt.click_by_role("button", film.region);
            rt.frame(0.5);
            rt.click_by_role("button", film.projection);
            rt.frame(0.5);
            let r = &rt.state.body.radiograph;
            assert_eq!(r.frame.film.file, film.file);
            assert_eq!(
                r.frame.image.size(),
                (film.width as u32, film.height as u32)
            );
            assert!(r.reveal);
            for e in rt.elements() {
                let [x, _, width, _] = e.rect;
                assert!(
                    x >= -0.5 && x + width <= W as f32 + 0.5,
                    "{} {:?} {:?} {:?}",
                    film.file,
                    e.label,
                    e.text,
                    e.rect
                );
            }
            rt.click_by_role("button", film.points[1].0);
            rt.frame(0.5);
            assert_eq!(rt.state.body.radiograph.selected, 1);
        }
    }

    #[test]
    fn mobile_and_desktop() {
        exercise::<320, 442>();
        exercise::<1280, 674>();
    }

    #[test]
    fn search_opens_matching_projection_only() {
        let mut s = AppState::new();
        let (_, study, landmark) = find("  ReTroSternal ").pop().unwrap();
        let initial = s.body.radiograph.frame.clone();
        jump(&mut s, study, landmark);
        assert!(!initial.started.get());
        let r = &s.body.radiograph;
        assert!(r.active && r.reveal);
        assert_eq!(r.frame.film.file, "chest-lat");
        assert_eq!(r.frame.film.points[r.selected].0, "Retrosternal space");
    }
}

pub(super) fn open(s: &mut AppState) {
    let b = &mut s.body;
    b.interrupt();
    b.hover = None;
    b.resources = false;
    b.listing = false;
    b.question = None;
    b.phone = Default::default();
    b.radiograph.active = true;
    b.radiograph.frame.load();
}

pub(super) fn find(query: &str) -> Vec<(&'static str, usize, usize)> {
    let query = query.trim().to_lowercase();
    let mut hits = Vec::new();
    for (study, f) in FILMS.iter().enumerate() {
        for (i, &(name, ..)) in f.points.iter().enumerate() {
            if name.to_lowercase().contains(&query) {
                hits.push((name, study, i));
            }
        }
    }
    hits
}

pub(super) fn jump(s: &mut AppState, study: usize, landmark: usize) {
    let Some(film) = FILMS.get(study) else { return };
    let Some(&(name, ..)) = film.points.get(landmark) else {
        return;
    };
    let r = &mut s.body.radiograph;
    r.quiz = false;
    if r.frame.film.file != film.file {
        r.select(film);
    }
    r.selected = landmark;
    r.reveal = true;
    r.search = TextEdit::new(name);
    open(s);
}

fn marker_color(name: &str) -> rune::Color {
    match name {
        "Trachea" | "Right lung" | "Left lung" | "Retrosternal space" => hexc("#68d6e8", BLUE),
        "Heart" | "Left heart border" | "Right hilum" | "Aortic knob" => RED,
        "Right diaphragm" | "Diaphragm" | "Right costophrenic angle" => GREEN,
        _ => TEXT,
    }
}

fn tabs() -> El {
    row()
        .gap(4.)
        .padding(3.)
        .radius(20.)
        .fill(PANEL)
        .border(1., BORDER)
        .center_y()
}

fn tab(label: &'static str, active: bool, action: impl Fn(&mut AppState) + 'static) -> El {
    el().h(31.)
        .px(8.)
        .radius(16.)
        .center()
        .fill(if active { TEXT } else { PANEL })
        .hover_fill(if active { TEXT } else { CARD_HI })
        .child(txt(label, 10.5, 600., if active { BG } else { MUTED }))
        .role("button")
        .label(label)
        .focusable(true)
        .on_press(action)
}

pub(super) fn view(s: &AppState, w: f32, h: f32) -> El {
    let r = &s.body.radiograph;
    let f = r.frame.film;
    let side = w >= 730. || (w >= 620. && h < 450.);
    let pad = if w >= 850. { 20. } else { 8. };
    let width = w - 2. * pad;
    let height = h - pad - 4.;
    let cw = if side {
        (w * 0.34).clamp(304., 340.)
    } else {
        width
    };
    let fw = if side { width - cw - 14. } else { width };
    let fh = if side {
        height - 50.
    } else {
        ((height - 58.) * 0.54).min(fw * 1.1)
    };
    let (x, y) = if side { (fw + 14., 0.) } else { (0., fh + 58.) };
    let mut views = tabs();
    for film in FILMS.iter().filter(|film| film.region == f.region) {
        views = views.child(tab(film.projection, f.file == film.file, move |s| {
            s.body.radiograph.select(film)
        }));
    }
    let modes = tabs()
        .child(tab("Explore", !r.quiz, |s| {
            let r = &mut s.body.radiograph;
            r.quiz = false;
            r.reveal = true;
        }))
        .child(tab("Quiz", r.quiz, |s| {
            let r = &mut s.body.radiograph;
            r.quiz = true;
            r.reveal = false;
            r.search = TextEdit::new("");
        }));
    let mut top = row().absolute(pad, 4.).w(fw).justify_between().child(views);
    let mut bottom = row().absolute(8., fh - 45.).w(fw - 16.).justify_end();
    if fw >= 390. {
        top = top.child(modes);
    } else {
        bottom = bottom.justify_between().child(modes);
    }
    if !r.quiz {
        bottom = bottom.child(
            tabs()
                .child(tab("Markers", r.reveal, |s| {
                    let r = &mut s.body.radiograph;
                    r.reveal = !r.reveal;
                }))
                .child(tab("No.", r.numbered && r.reveal, |s| {
                    let r = &mut s.body.radiograph;
                    r.numbered = !(r.reveal && r.numbered);
                    r.reveal = true;
                })),
        );
    }
    let inset = if fh > 480. { 48. } else { 8. };
    el().size(w, h)
        .fill(BG)
        .child(top)
        .child(
            el().absolute(pad, 54.)
                .size(fw, fh)
                .radius(17.)
                .fill(rune::Color::BLACK)
                .border(1., BORDER)
                .child(
                    r.film(fw - 16., (fh - inset - 50.).max(1.))
                        .absolute(8., inset),
                )
                .child(bottom),
        )
        .child(r.inspector(cw, height - y).absolute(pad + x, 4. + y))
}
