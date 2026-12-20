//! Selected axial cryosections. Provenance: apps/web/anatomy/sections/README.md.
mod plates;

use super::{AppState, Pixels, chip};
use crate::theme::*;
use plates::{PLATES, Plate};
use rune::{El, LiveText, ScrollSpec, Tx, col, el, row};
use std::{
    cell::{Cell, OnceCell},
    rc::Rc,
};

pub(super) struct Sections {
    pub active: bool,
    frame: Rc<Frame>,
    marked: bool,
}

impl Default for Sections {
    fn default() -> Self {
        Self {
            active: false,
            frame: Frame::new(&PLATES[1]),
            marked: false,
        }
    }
}

struct Frame {
    plate: &'static Plate,
    rgb: OnceCell<Vec<u8>>,
    pixels: Pixels,
    status: LiveText,
    point: Cell<usize>,
    zoom: Cell<bool>,
}

impl Frame {
    fn new(plate: &'static Plate) -> Rc<Self> {
        Rc::new(Self {
            plate,
            rgb: OnceCell::new(),
            pixels: Pixels::new(),
            status: LiveText::new("Loading section…"),
            point: Cell::new(0),
            zoom: Cell::new(false),
        })
    }

    fn load(self: &Rc<Self>) {
        let url = format!("anatomy/sections/{}.rgb", self.plate.id);
        #[cfg(target_arch = "wasm32")]
        {
            let target = Rc::downgrade(self);
            wasm_bindgen_futures::spawn_local(async move {
                let bytes = fetch(&url).await.ok();
                if let Some(frame) = target.upgrade() {
                    frame.finish(bytes);
                }
            });
        }
        #[cfg(not(target_arch = "wasm32"))]
        self.finish(
            std::fs::read(format!(
                "{}/../../apps/web/{url}",
                env!("CARGO_MANIFEST_DIR")
            ))
            .ok(),
        );
    }

    fn finish(&self, bytes: Option<Vec<u8>>) {
        let (w, h) = self.plate.size;
        if let Some(data) = bytes.filter(|b| b.len() == w * h * 3) {
            let _ = self.rgb.set(data);
            self.refresh();
            self.status.set("");
        } else {
            self.status.set("Reselect this region to retry");
        }
    }

    fn crop(&self) -> (usize, usize, usize, usize) {
        let (w, h) = self.plate.size;
        if !self.zoom.get() {
            return (0, 0, w, h);
        }
        let (_, x, y) = self.plate.points[self.point.get()];
        let side = w.min(h) / 2;
        let left = (2 * x).saturating_sub(side / 2).min(w - side);
        let top = (2 * y).saturating_sub(side / 2).min(h - side);
        (left, top, side, side)
    }

    fn refresh(&self) {
        let Some(rgb) = self.rgb.get() else { return };
        let (left, top, w, h) = self.crop();
        let mut pixels = Vec::with_capacity(w * h * 4);
        for y in top..top + h {
            let start = (y * self.plate.size.0 + left) * 3;
            for p in rgb[start..start + w * 3].chunks_exact(3) {
                pixels.extend_from_slice(&[p[0], p[1], p[2], 255]);
            }
        }
        self.pixels.set(w as u32, h as u32, pixels);
    }
}

#[cfg(target_arch = "wasm32")]
async fn fetch(url: &str) -> Result<Vec<u8>, wasm_bindgen::JsValue> {
    use wasm_bindgen::JsCast;
    use wasm_bindgen_futures::JsFuture;
    let response = JsFuture::from(web_sys::window().unwrap().fetch_with_str(url))
        .await?
        .dyn_into::<web_sys::Response>()?;
    if !response.ok() {
        return Err("Section unavailable".into());
    }
    let buffer = JsFuture::from(response.array_buffer()?).await?;
    Ok(js_sys::Uint8Array::new(&buffer).to_vec())
}

impl Sections {
    fn select(&mut self, plate: &'static Plate) {
        self.frame = Frame::new(plate);
        self.marked = false;
        self.frame.load();
    }

    fn image(&self, w: f32, h: f32) -> El {
        let frame = &self.frame;
        let (left, top, width, height) = frame.crop();
        let scale = (w / width as f32).min(h / height as f32);
        let (iw, ih) = (width as f32 * scale, height as f32 * scale);
        let mut image = el()
            .absolute((w - iw) / 2., (h - ih) / 2.)
            .size(iw, ih)
            .child(el().absolute(0., 0.).size(iw, ih).pixels(&frame.pixels));
        if self.marked {
            let (_, x, y) = frame.plate.points[frame.point.get()];
            let x = (2 * x - left) as f32 * scale;
            let y = (2 * y - top) as f32 * scale;
            image = image.child(
                el().absolute(x - 11., y - 11.)
                    .size(22., 22.)
                    .radius(11.)
                    .border(2., GOLD)
                    .child(
                        el().absolute(2., 2.)
                            .size(18., 18.)
                            .radius(9.)
                            .border(1., BG),
                    ),
            );
        }
        el().size(w, h)
            .center()
            .fill(INSET)
            .child(txt("Reselect this region to retry", 12., 600., TEXT).live_text(&frame.status))
            .child(image)
    }

    fn controls(&self, w: f32) -> El {
        let f = &self.frame;
        let p = f.plate;
        let mut regions = row().w(w).flex_wrap().gap(5.);
        for plate in PLATES {
            regions = regions.child(chip(plate.region, p.id == plate.id, move |s| {
                s.body.sections.select(plate)
            }));
        }
        let mut points = row().w(w).flex_wrap().gap(5.);
        for (i, &(name, ..)) in p.points.iter().enumerate() {
            points = points.child(chip(name, self.marked && i == f.point.get(), move |s| {
                let r = &mut s.body.sections;
                r.marked = true;
                r.frame.point.set(i);
                if r.frame.zoom.get() {
                    r.frame.refresh();
                }
            }));
        }
        col().w(w).gap(10.)
            .child(eyebrow(format!("AXIAL  ·  CRYOSECTION {}", p.id)))
            .child(regions)
            .child(note("Anterior at top · Subject’s right on the left", MUTED))
            .child(section_title("Landmarks"))
            .child(points)
            .child(row().w(w).gap(5.).flex_wrap()
                .child(chip(if self.marked { "Hide marker" } else { "Show marker" }, self.marked, |s| {
                    let r = &mut s.body.sections;
                    r.marked = !r.marked;
                }))
                .child(chip(if f.zoom.get() { "Full section" } else { "Zoom in" }, f.zoom.get(), |s| {
                    let r = &mut s.body.sections;
                    let zoom = !r.frame.zoom.get();
                    r.marked |= zoom;
                    r.frame.zoom.set(zoom);
                    r.frame.refresh();
                })))
            .child(lead(p.guide))
            .child(rule_line())
            .child(txt("Visible Human Project®  ↗", 12., 650., GOLD)
                .role("button").focusable(true)
                .on_press(|_: &mut AppState, tx: &mut Tx| {
                    let _ = tx.open_url("https://www.nlm.nih.gov/research/visible/visible_human.html");
                }))
            .child(lead("Courtesy of the U.S. National Library of Medicine"))
            .child(note("Public domain · Historical samples do not reflect the most current or accurate data available from NLM.", MUTED))
            .child(el().h(12.))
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
    b.sections.active = true;
    if b.sections.frame.rgb.get().is_none() {
        b.sections.select(b.sections.frame.plate);
    }
}

pub(super) fn view(s: &AppState, w: f32, h: f32) -> El {
    let r = &s.body.sections;
    let side = w >= 730. || (w >= 560. && h < 450.);
    let width = w - 24.;
    let height = (h - 20.).max(1.);
    let cw = if side {
        (w * 0.34).clamp(244., 328.)
    } else {
        width
    };
    let (iw, ih, x, y) = if side {
        (width - cw - 16., height, width - cw, 0.)
    } else {
        let ih = height * 0.48;
        (width, ih, 0., ih + 10.)
    };
    el().size(w, h)
        .fill(BG)
        .child(r.image(iw, ih).absolute(12., 10.))
        .child(scrollable(
            format!("sections-controls-{}", r.frame.plate.id),
            col()
                .absolute(12. + x, 10. + y)
                .size(cw, (height - y).max(1.))
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(r.controls(cw - 12.)),
        ))
}
