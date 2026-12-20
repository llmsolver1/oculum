//! Right-orbit T1 recognition. The marker and reveal use the same consensus map.
use super::learning::{message, prompt};
use crate::{
    eye::mri::{TISSUES, Volume, cache::Asset},
    state::AppState,
    theme::*,
};
use oculum_content::{Content, Text, catalogue, derive};
use rune::{Color, El, Pixels, ScrollSpec, col, el, row};
use std::rc::Rc;

/// The quiz this view runs.
const QUIZ: &str = "mr-eye";
/// The volume's planes in `Case::plane` order, as the pack names them.
const PLANE_KEYS: [&str; 3] = ["axial", "coronal", "sagittal"];

/// A scan-recognition quiz as written in the `learning` pack (section `learning_scan_quizzes`).
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub(super) struct ScanQuizDef {
    pub key: String,
    pub title: Text,
    /// The question under the image.
    pub prompt: Text,
    /// Shown with the answer, under the explanation.
    pub reveal: Text,
    /// Source and licence of the images.
    pub credit: Text,
    pub planes: Vec<PlaneDef>,
    /// The explanation for each label value of the atlas.
    pub clues: Vec<ClueDef>,
}

impl Content for ScanQuizDef {
    const SECTION: &'static str = "learning_scan_quizzes";
    fn key(&self) -> &str {
        &self.key
    }
}

/// One slicing plane: its name and the screen directions of the slice.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub(super) struct PlaneDef {
    /// One of [`PLANE_KEYS`].
    pub key: String,
    pub name: Text,
    pub orientation: Text,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub(super) struct ClueDef {
    /// Label value in the MR-Eye atlas (index into `TISSUES`).
    pub label: usize,
    pub answer: Text,
    pub clue: Text,
}

/// The quiz's text from the `learning` pack. Missing text is empty (and a test fails).
struct Quiz {
    title: &'static str,
    prompt: &'static str,
    reveal: &'static str,
    credit: &'static str,
    /// Name and screen orientation of each plane.
    planes: [(&'static str, &'static str); 3],
    /// The explanation of each atlas label.
    clues: [(&'static str, &'static str); TISSUES.len()],
}

impl Quiz {
    fn clue(&self, label: usize) -> &'static str {
        self.clues.get(label).map_or("", |c| c.1)
    }
    fn answer(&self, label: usize) -> &'static str {
        self.clues.get(label).map_or("", |c| c.0)
    }
}

fn quiz() -> &'static Quiz {
    derive(|reg| {
        let def = catalogue::<ScanQuizDef>().get(QUIZ);
        let text = |field: fn(&'static ScanQuizDef) -> &'static Text| {
            def.map_or("", |d| reg.text(field(d)))
        };
        Quiz {
            title: def.map_or(QUIZ, |d| reg.text(&d.title)),
            prompt: text(|d| &d.prompt),
            reveal: text(|d| &d.reveal),
            credit: text(|d| &d.credit),
            planes: PLANE_KEYS.map(|key| {
                def.and_then(|d| d.planes.iter().find(|p| p.key == key))
                    .map_or((key, ""), |p| (reg.text(&p.name), reg.text(&p.orientation)))
            }),
            clues: std::array::from_fn(|label| {
                def.and_then(|d| d.clues.iter().find(|c| c.label == label))
                    .map_or((TISSUES[label].0, ""), |c| {
                        (reg.text(&c.answer), reg.text(&c.clue))
                    })
            }),
        }
    })
}

#[derive(Clone, Copy)]
struct Case {
    id: usize,
    plane: usize,
    female: bool,
}

#[derive(Default)]
struct Slice {
    w: usize,
    h: usize,
    index: usize,
    target: usize,
    samples: Vec<[u8; 2]>,
}

impl Case {
    fn slice(self, volume: &Volume) -> Slice {
        let [w, h, depth] = volume.size(self.plane);
        let index = (0..depth)
            .max_by_key(|&i| volume.area(self.plane, i, self.id))
            .unwrap();
        let mut samples = Vec::with_capacity(w * h);
        for y in 0..h {
            for x in 0..w {
                let (value, label) = volume.sample(volume.point(self.plane, x, y, index));
                samples.push([value, label as u8]);
            }
        }
        // Maximise distance to the edge of the mask. Centroids can land in the
        // wrong compartment, particularly for fat surrounding another tissue.
        let inside = |i: usize| samples[i][1] as usize == self.id;
        let target = (0..samples.len())
            .filter(|&i| inside(i))
            .max_by_key(|&i| {
                let (x, y) = (i % w, i / w);
                let limit = x.min(w - x - 1).min(y).min(h - y - 1);
                (1..=limit)
                    .take_while(|&r| {
                        (y - r..=y + r).all(|v| (x - r..=x + r).all(|u| inside(v * w + u)))
                    })
                    .count()
            })
            .expect("each MR-Eye template contains all nine tissues");
        Slice {
            w,
            h,
            index,
            target,
            samples,
        }
    }
}

impl Slice {
    fn draw(&self, image: &Pixels, reveal: bool) {
        let label = self.samples[self.target][1];
        let mut rgba = Vec::with_capacity(self.samples.len() * 4);
        for &[v, id] in &self.samples {
            if reveal && id == label {
                rgba.extend([170 + v / 3, 119 + v / 3, 24 + v / 3, 255]);
            } else {
                rgba.extend([v, v, v, 255]);
            }
        }
        image.set(self.w as u32, self.h as u32, rgba);
    }
}

#[derive(Default)]
pub(super) struct Practice {
    pub active: bool,
    cases: Vec<Case>,
    missed: Vec<Case>,
    review: bool,
    current: usize,
    chosen: Option<usize>,
    choices: [usize; 4],
    pending: Option<Rc<Asset<Volume>>>,
    slice: Slice,
    image: Pixels,
    seed: u32,
}

fn shuffle<T>(items: &mut [T], seed: &mut u32) {
    for i in (1..items.len()).rev() {
        *seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        items.swap(i, ((*seed as u64 * (i + 1) as u64) >> 32) as usize);
    }
}

impl Practice {
    fn start(&mut self, review: bool) {
        self.review = review;
        self.current = 0;
        if review {
            self.cases = std::mem::take(&mut self.missed);
        } else {
            self.missed.clear();
            let mut ids = [1, 2, 3, 4, 5, 6, 7, 8, 9];
            shuffle(&mut ids, &mut self.seed);
            self.cases = ids
                .into_iter()
                .enumerate()
                .map(|(i, id)| Case {
                    id,
                    plane: i % 3,
                    female: (i + (self.seed >> 31) as usize) % 2 == 0,
                })
                .collect();
        }
        shuffle(&mut self.cases, &mut self.seed);
        self.load();
    }

    fn load(&mut self) {
        self.chosen = None;
        let case = self.cases[self.current];
        let asset = Volume::request(case.female);
        let Some(volume) = asset.ready() else {
            self.pending = Some(asset);
            return;
        };
        self.pending = None;
        self.slice = case.slice(&volume);
        self.slice.draw(&self.image, false);
        let mut others: Vec<_> = (1..TISSUES.len()).filter(|&id| id != case.id).collect();
        shuffle(&mut others, &mut self.seed);
        self.choices = [case.id, others[0], others[1], others[2]];
        shuffle(&mut self.choices, &mut self.seed);
    }

    fn answer(&mut self, id: usize) {
        if self.chosen.is_some() || self.pending.is_some() {
            return;
        }
        self.chosen = Some(id);
        let case = self.cases[self.current];
        if case.id != id {
            self.missed.push(case);
        }
        self.slice.draw(&self.image, true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quiz_has_an_answer_and_explanation_for_every_label() {
        let defs = catalogue::<ScanQuizDef>();
        assert!(defs.errors().is_empty(), "{:?}", defs.errors());
        let d = defs.get(QUIZ).unwrap();
        assert_eq!(
            d.planes.iter().map(|p| p.key.as_str()).collect::<Vec<_>>(),
            PLANE_KEYS
        );
        assert!(
            quiz()
                .planes
                .iter()
                .all(|(name, orientation)| !name.is_empty() && !orientation.is_empty())
        );
        assert_eq!(d.clues.len(), TISSUES.len() - 1);
        for (i, c) in d.clues.iter().enumerate() {
            assert_eq!(c.label, i + 1);
            assert_eq!(quiz().answer(c.label), TISSUES[c.label].0);
            assert!(!quiz().clue(c.label).is_empty());
        }
    }

    #[test]
    fn every_marker_hits_its_atlas_label() {
        for female in [false, true] {
            for plane in 0..3 {
                for id in 1..TISSUES.len() {
                    let volume = Volume::request(female).ready().unwrap();
                    let slice = Case { id, plane, female }.slice(&volume);
                    assert_eq!(slice.samples[slice.target][1] as usize, id);
                }
            }
        }
    }

    #[test]
    fn review_repeats_only_missed_images() {
        let mut p = Practice::default();
        p.start(false);
        let mut ids = p.cases.iter().map(|case| case.id).collect::<Vec<_>>();
        ids.sort_unstable();
        assert_eq!(ids, (1..=9).collect::<Vec<_>>());
        for plane in 0..3 {
            assert_eq!(p.cases.iter().filter(|case| case.plane == plane).count(), 3);
        }
        let original = p.slice.samples.clone();
        p.answer(*p.choices.iter().find(|&&id| id != p.cases[0].id).unwrap());
        p.answer(p.cases[0].id);
        for i in 1..p.cases.len() {
            p.current = i;
            p.load();
            p.answer(p.cases[i].id);
        }
        p.start(true);
        assert_eq!(p.cases.len(), 1);
        assert_eq!(p.slice.samples, original);
        assert!(p.chosen.is_none());
        assert!(p.missed.is_empty());
    }
}

pub(super) fn open(s: &mut AppState) {
    let p = &mut s.body.practice;
    p.active = true;
    p.seed ^= (s.clock * 1000.) as u32;
    p.start(false);
}

fn scan(p: &Practice, width: f32, height: f32) -> El {
    let case = p.cases[p.current];
    let (plane, orientation) = quiz().planes[case.plane];
    let group = if case.female {
        prompt("scan-female")
    } else {
        prompt("scan-male")
    };
    let slice = &p.slice;
    let scale = (width / slice.w as f32).min(height / slice.h as f32);
    let (w, h) = (slice.w as f32 * scale, slice.h as f32 * scale);
    let x = (slice.target % slice.w) as f32 * scale + scale / 2.;
    let y = (slice.target / slice.w) as f32 * scale + scale / 2.;
    let gap = scale.max(4.);
    let mut image = el().size(w, h).pixels(&p.image);
    for (left, top, dx, dy) in [
        (0., y - 1., x - gap, 2.),
        (x + gap, y - 1., w - x - gap, 2.),
        (x - 1., 0., 2., y - gap),
        (x - 1., y + gap, 2., h - y - gap),
    ] {
        if dx > 0. && dy > 0. {
            image = image.child(el().absolute(left, top).size(dx, dy).fill(ACCENT));
        }
    }
    col()
        .w(width)
        .gap(8.)
        .child(txt(
            message("scan-slice", &[&plane, &(slice.index + 1), &group]),
            11.,
            600.,
            TEXT,
        ))
        .child(
            el().size(width, height)
                .center()
                .fill(Color::srgb(0x030405))
                .radius(12.)
                .child(image),
        )
        .child(txt(orientation, 11., 550., MUTED))
}

fn question(p: &Practice, width: f32) -> El {
    let id = p.cases[p.current].id;
    let mut panel = col().w(width).gap(10.);
    if let Some(chosen) = p.chosen {
        panel = if chosen == id {
            panel.child(txt(prompt("scan-correct"), 13., 650., GREEN))
        } else {
            panel.child(txt(
                message("scan-wrong", &[&quiz().answer(chosen)]),
                13.,
                650.,
                RED,
            ))
        };
        panel = panel
            .child(section_title(quiz().answer(id)))
            .child(para(quiz().clue(id), 13., PANEL_TEXT))
            .child(para(quiz().reveal, 11., ACCENT_INK));
        if p.current + 1 < p.cases.len() {
            panel = panel.child(
                button(prompt("scan-next"), true, |s| {
                    let p = &mut s.body.practice;
                    p.current += 1;
                    p.load();
                })
                .h(42.)
                .w_full(),
            );
        } else {
            let n = p.cases.len();
            panel = panel.child(rule_line()).child(section_title(message(
                "scan-score",
                &[&(n - p.missed.len()), &n],
            )));
            if !p.missed.is_empty() {
                panel = panel.child(
                    button(
                        message("scan-review-count", &[&p.missed.len()]),
                        true,
                        |s| s.body.practice.start(true),
                    )
                    .h(42.)
                    .w_full(),
                );
            }
            panel = panel.child(
                button(prompt("scan-new-round"), p.missed.is_empty(), open)
                    .h(42.)
                    .w_full(),
            );
        }
    } else {
        panel = panel.child(section_title(quiz().prompt));
        for choice in p.choices {
            panel = panel.child(
                button(quiz().answer(choice), false, move |s| {
                    s.body.practice.answer(choice);
                })
                .h(42.)
                .w_full(),
            );
        }
    }
    panel
}

pub(super) fn view(s: &AppState, w: f32, h: f32) -> El {
    let p = &s.body.practice;
    if let Some(asset) = &p.pending {
        return asset
            .loading(
                prompt("scan-loading"),
                |s| s.body.practice.load(),
                |s| s.body.practice.active = false,
            )
            .size(w, h);
    }
    let wide = w >= 660.;
    let width = (w - 32.).min(1080.);
    let panel_w = if wide {
        (width * 0.39).min(360.)
    } else {
        width
    };
    let scan_w = if wide { width - panel_w - 20. } else { width };
    let scan_h = if wide {
        (h - 150.).max(230.)
    } else {
        (h - 440.).clamp(200., 440.)
    };
    let title = if p.review {
        prompt("scan-review")
    } else {
        quiz().title
    };
    let answered = p.current + usize::from(p.chosen.is_some());
    let header = row()
        .w_full()
        .h(54.)
        .px(16.)
        .center_y()
        .justify_between()
        .child(txt(
            format!("{title}  ·  {} / {}", p.current + 1, p.cases.len()),
            13.,
            650.,
            TEXT,
        ))
        .child(txt(
            message("scan-total", &[&(answered - p.missed.len())]),
            11.,
            600.,
            GREEN,
        ))
        .child(
            button("Exit", false, |s| s.body.practice.active = false)
                .h(34.)
                .w(62.),
        );
    let layout = if wide { row().center_y() } else { col() };
    col()
        .size(w, h)
        .fill(BG)
        .child(header)
        .child(rule_line())
        .child(scrollable(
            "practice".into(),
            col()
                .w_full()
                .grow(1.)
                .min_h(0.)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .padding(16.)
                .gap(14.)
                .child(
                    row().w_full().center().child(
                        layout
                            .w(width)
                            .gap(20.)
                            .child(scan(p, scan_w, scan_h))
                            .child(question(p, panel_w)),
                    ),
                )
                .child(para(quiz().credit, 10., MUTED)),
        ))
}
