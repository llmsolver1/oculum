//! Regional readings of public-domain Gray plates. See `oculum-import archive`.
use super::*;
use catalog::PLATES;
use rune::LiveText;

mod catalog;
mod sources;
#[cfg(test)]
mod tests;

struct Plate {
    number: u16,
    region: &'static str,
    title: &'static str,
    reading: &'static str,
    focus: [f32; 2],
}

#[derive(Default)]
pub(super) struct Archive {
    pub active: bool,
    search: TextEdit,
    region: Option<&'static str>,
    reader: Option<Reader>,
}

struct Reader {
    index: usize,
    image: Pixels,
    status: LiveText,
    size: [f32; 2],
    center: [f32; 2],
    start: [f32; 2],
    zoom: f32,
}

fn decode(number: u16, data: &[u8], image: &Pixels) -> Option<()> {
    let w = u16::from_le_bytes(data.get(..2)?.try_into().ok()?) as u32;
    let h = u16::from_le_bytes(data.get(2..4)?.try_into().ok()?) as u32;
    if [w as f32, h as f32] != sources::source(number).0 || data.len() != 772 + (w * h) as usize {
        return None;
    }
    let (palette, samples) = data[4..].split_at(768);
    let mut rgba = Vec::with_capacity(samples.len() * 4);
    for &sample in samples {
        let i = 3 * sample as usize;
        rgba.extend_from_slice(&palette[i..i + 3]);
        rgba.push(255);
    }
    image.set(w, h, rgba);
    Some(())
}

#[cfg(target_arch = "wasm32")]
async fn load(number: u16) -> Option<Vec<u8>> {
    use wasm_bindgen::JsCast;
    use wasm_bindgen_futures::JsFuture;
    let path = format!("anatomy/archive/{number}.idx");
    let response = JsFuture::from(web_sys::window()?.fetch_with_str(&path))
        .await
        .ok()?
        .dyn_into::<web_sys::Response>()
        .ok()?;
    if !response.ok() {
        return None;
    }
    let bytes = JsFuture::from(response.array_buffer().ok()?).await.ok()?;
    Some(js_sys::Uint8Array::new(&bytes).to_vec())
}

impl Archive {
    fn select(&mut self, index: usize) {
        let number = PLATES[index].number;
        let size = sources::source(number).0;
        // Separate live handles per request: late responses cannot overwrite a newer plate.
        let image = Pixels::new();
        let status = LiveText::new("Loading illustration…");
        self.reader = Some(Reader {
            index,
            size,
            image: image.clone(),
            status: status.clone(),
            center: size.map(|v| v / 2.),
            start: [0.; 2],
            zoom: 1.,
        });
        let publish = move |data: Option<Vec<u8>>| {
            let ok = data.and_then(|d| decode(number, &d, &image)).is_some();
            status.set(if ok {
                ""
            } else {
                "Unavailable · press Reload below"
            });
        };
        #[cfg(target_arch = "wasm32")]
        wasm_bindgen_futures::spawn_local(async move { publish(load(number).await) });
        #[cfg(not(target_arch = "wasm32"))]
        publish(
            std::fs::read(format!(
                "{}/../../apps/web/anatomy/archive/{number}.idx",
                env!("CARGO_MANIFEST_DIR")
            ))
            .ok(),
        );
    }

    fn matches(&self) -> Vec<usize> {
        let query = self.search.text.to_lowercase();
        PLATES
            .iter()
            .enumerate()
            .filter_map(|(i, p)| {
                if self.region.is_some_and(|r| r != p.region) {
                    return None;
                }
                if query.is_empty() {
                    return Some(i);
                }
                let text =
                    format!("{} {} {} {}", p.number, p.region, p.title, p.reading).to_lowercase();
                query
                    .split_whitespace()
                    .all(|word| text.contains(word))
                    .then_some(i)
            })
            .collect()
    }

    fn index(&self, w: f32, h: f32, matches: &[usize]) -> El {
        let width = (w - 24.).clamp(1., 1020.);
        let x = (w - width) / 2.;
        let bar = row()
            .absolute(x, 10.)
            .w(width)
            .center_y()
            .justify_between()
            .child(chip("← Explore", false, |s| {
                s.body.archive.active = false;
                s.body.left = true;
            }))
            .child(eyebrow("HISTORICAL PLATES"))
            .child(txt(
                format!("{} / {}", matches.len(), PLATES.len()),
                11.,
                600.,
                TEXT,
            ));
        let search = row()
            .absolute(x, 52.)
            .w(width)
            .gap(8.)
            .center_y()
            .child(
                text_input(&self.search, style(12., 450.))
                    .key("archive-search")
                    .label("Search historical illustrations")
                    .placeholder("Region, structure or figure", MUTED)
                    .single_line()
                    .grow(1.)
                    .min_w(0.)
                    .h(42.)
                    .padding(10.)
                    .radius(10.)
                    .fill(INSET)
                    .border(1., BORDER)
                    .color(TEXT)
                    .on_edit(|s: &mut AppState| &mut s.body.archive.search),
            )
            .child(chip("Reset", false, |s| {
                s.body.archive.search = TextEdit::new("");
                s.body.archive.region = None;
            }));
        let inner = width - 12.;
        let mut filters =
            row()
                .w(inner)
                .flex_wrap()
                .gap(6.)
                .child(chip("All", self.region.is_none(), |s| {
                    s.body.archive.region = None
                }));
        for group in PLATES.chunk_by(|a, b| a.region == b.region) {
            let r = group[0].region;
            filters = filters.child(chip(r, self.region == Some(r), move |s| {
                s.body.archive.region = Some(r)
            }));
        }
        let columns = (inner / 270.).floor().clamp(1., 3.);
        let cell = (inner - (columns - 1.) * 8.) / columns;
        let mut grid = row().w(inner).gap(8.).flex_wrap();
        for &i in matches {
            let p = &PLATES[i];
            grid = grid.child(
                col()
                    .w(cell)
                    .gap(5.)
                    .padding(12.)
                    .radius(9.)
                    .key(format!("gray-{}", p.number))
                    .fill(CARD)
                    .hover_fill(CARD_HI)
                    .border(1., BORDER)
                    .role("button")
                    .focusable(true)
                    .child(eyebrow(format!(
                        "{}   /   FIG. {}",
                        p.region.to_uppercase(),
                        p.number
                    )))
                    .child(para(p.title, 15., TEXT))
                    .on_press(move |s: &mut AppState| s.body.archive.select(i)),
            );
        }
        if matches.is_empty() {
            grid = grid.child(lead(
                "No matching plates. Reset the filters or try a shorter term.",
            ));
        }
        let list = col().absolute(x, 106.).size(width, (h - 110.).max(1.))
            .key(format!("gray-results-{:?}-{}", self.region, self.search.text))
            .scroll(ScrollSpec { stick_bottom: false })
            .child(col().w(inner).gap(14.).child(filters)
                .child(note("Henry Gray · Anatomy of the Human Body (1918). Select a plate to load its illustration and reading.", MUTED))
                .child(grid).child(el().h(12.)));
        el().size(w, h)
            .fill(BG)
            .child(bar)
            .child(search)
            .child(scrollable("archive-index".into(), list))
    }
}

impl Reader {
    fn magnify(&mut self, zoom: f32) {
        self.zoom = zoom.clamp(1., 6.);
        if self.zoom == 1. {
            self.center = self.size.map(|v| v / 2.);
        }
    }

    fn drawing(&self, w: f32, h: f32) -> El {
        let [iw, ih] = self.size;
        let scale = (w / iw).min(h / ih) * self.zoom;
        let bounds = [iw.min(w / scale) / 2., ih.min(h / scale) / 2.];
        let constrain = move |[x, y]: [f32; 2]| {
            [
                x.clamp(bounds[0], iw - bounds[0]),
                y.clamp(bounds[1], ih - bounds[1]),
            ]
        };
        let [x, y] = constrain(self.center);
        el().size(w, h)
            .clip_rounded(6.)
            .fill(INSET)
            .center()
            .child(
                txt("Unavailable · press Reload below", 12., 500., MUTED).live_text(&self.status),
            )
            .child(
                el().absolute(w / 2. - x * scale, h / 2. - y * scale)
                    .size(iw * scale, ih * scale)
                    .pixels(&self.image),
            )
            .on_drag(move |s: &mut AppState, d: &mut Drag, tx: &mut Tx| {
                let Some(a) = &mut s.body.archive.reader else {
                    return;
                };
                match d.phase {
                    Phase::Down => a.start = constrain(a.center),
                    Phase::Move => {
                        a.center =
                            constrain([a.start[0] - d.dx / scale, a.start[1] - d.dy / scale]);
                        tx.instant();
                    }
                    Phase::Up => {}
                }
            })
            .on_wheel(move |s: &mut AppState, e: rune::WheelEvent, tx: &mut Tx| {
                // Two-finger touch drag pans the zoomed plate; other wheels scroll the page.
                let Some(a) = &mut s.body.archive.reader else {
                    return false;
                };
                if !e.touch {
                    return false;
                }
                a.center = constrain([a.center[0] - e.dx / scale, a.center[1] - e.dy / scale]);
                tx.instant();
                true
            })
            .on_magnify(|s: &mut AppState, e: rune::MagnifyEvent, tx: &mut Tx| {
                if let Some(a) = &mut s.body.archive.reader {
                    a.magnify(a.zoom * (1. + e.delta));
                    tx.instant();
                }
                true
            })
    }

    fn notes(&self, w: f32) -> El {
        let p = &PLATES[self.index];
        let credit = match p.number {
            112 | 1160 => " Caption credit: Spalteholz.",
            784 => " Modified from Testut.",
            810 => " Caption credit: Testut.",
            1032 => " Caption credit: Poirier and Charpy.",
            _ => "",
        };
        col().w(w).gap(10.)
            .child(eyebrow(format!("{}   /   FIG. {}", p.region.to_uppercase(), p.number)))
            .child(para(p.title, 17., TEXT))
            .child(lead(p.reading))
            .child(rule_line())
            .child(note(format!("Henry Gray · Anatomy of the Human Body (1918). Wikimedia Commons credits Henry Vandyke Carter.{credit} Original labels use historical terminology."), MUTED))
            .child(txt("Public domain · Wikimedia Commons ↗", 10., 600., GOLD)
                .role("button").focusable(true).on_press(move |_: &mut AppState, tx: &mut Tx| {
                    let _ = tx.open_url(&format!("https://commons.wikimedia.org/w/index.php?title=File:Gray{}.png&oldid={}", p.number, sources::source(p.number).1));
                }))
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
    b.archive.active = true;
    b.archive.reader = None;
}

pub(super) fn view(s: &AppState, w: f32, h: f32) -> El {
    let archive = &s.body.archive;
    let matches = archive.matches();
    let Some(a) = &archive.reader else {
        return archive.index(w, h, &matches);
    };
    let side = w >= 720. || (w >= 530. && h < 470.);
    let width = (w - 24.).max(1.);
    let height = (h - 62.).max(1.);
    let notes_w = if side {
        (w * 0.34).clamp(228., 340.)
    } else {
        width
    };
    let stage_w = if side { width - notes_w - 16. } else { width };
    let stage_h = if side { height } else { height * 0.57 };
    let (nx, ny) = if side {
        (stage_w + 16., 0.)
    } else {
        (0., stage_h + 8.)
    };
    let n = matches.len();
    let index = a.index;
    let Some(i) = matches.iter().position(|&j| j == index) else {
        return archive.index(w, h, &matches);
    };
    let prev = matches[(i + n - 1) % n];
    let next = matches[(i + 1) % n];
    let mut bar = row()
        .absolute(12., 10.)
        .w(width)
        .center_y()
        .justify_between()
        .child(chip("← Index", false, |s| s.body.archive.reader = None));
    if w >= 420. {
        bar = bar.child(eyebrow("HISTORICAL PLATES"));
    }
    if n > 1 {
        bar = bar.child(
            row()
                .gap(6.)
                .center_y()
                .child(chip("←", false, move |s| s.body.archive.select(prev)))
                .child(txt(format!("{} / {n}", i + 1), 11., 600., TEXT))
                .child(chip("→", false, move |s| s.body.archive.select(next))),
        );
    }
    let mut tools = row()
        .absolute(12., 52. + stage_h - 36.)
        .w(stage_w)
        .center_y()
        .justify_center()
        .gap(5.);
    for label in ["Fit", "Detail", "−", "+"] {
        tools = tools.child(chip(label, label == "Fit" && a.zoom == 1., move |s| {
            let Some(a) = &mut s.body.archive.reader else {
                return;
            };
            match label {
                "Fit" => a.magnify(1.),
                "Detail" => {
                    a.center = PLATES[a.index].focus;
                    a.magnify(2.5);
                }
                "−" => a.magnify(a.zoom / 1.5),
                _ => a.magnify(a.zoom * 1.5),
            }
        }));
    }
    tools = tools.child(chip("Reload", false, move |s| s.body.archive.select(index)));
    el().size(w, h)
        .fill(BG)
        .child(bar)
        .child(
            a.drawing(stage_w, (stage_h - 44.).max(1.))
                .absolute(12., 52.),
        )
        .child(tools)
        .child(scrollable(
            "archive-notes".into(),
            col()
                .absolute(12. + nx, 52. + ny)
                .key(format!("archive-reading-{index}"))
                .size(notes_w, (height - ny).max(1.))
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(a.notes(notes_w - 12.)),
        ))
}
