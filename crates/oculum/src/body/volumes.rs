//! Linked CT reformats. See apps/web/anatomy/volumes/README.md for provenance.
use super::Body;
use crate::{state::AppState, theme::*};
use rune::{
    Color, Cx, Drag, El, Key, Phase, Pixels, ScrollSpec, TextEdit, Tx, WheelEvent, col, el, row,
    text_input,
};
use std::{
    cell::{Cell, OnceCell},
    rc::Rc,
};

mod controls;
mod points;
mod scan;
use points::STUDIES;

struct Study {
    title: &'static str,
    file: &'static str,
    size: [usize; 3],
    bytes: usize,
    #[cfg_attr(not(any(target_arch = "wasm32", test)), allow(dead_code))]
    adler: u32,
    preset: usize,
    plane: usize,
    points: &'static [(&'static str, [usize; 3])],
}

type Download = OnceCell<Result<Vec<u8>, ()>>;

#[cfg(target_arch = "wasm32")]
fn decode(study: &Study, bytes: Vec<u8>) -> Result<Vec<u8>, ()> {
    use std::io::Read;
    if bytes.len() != study.bytes {
        return Err(());
    }
    let expected = study.size.iter().product::<usize>();
    if study.file == STUDIES[0].file {
        return (bytes.len() == expected).then_some(bytes).ok_or(());
    }
    // Pin the zlib trailer to this study; the decoder validates it against the output.
    if !bytes.ends_with(&study.adler.to_be_bytes()) {
        return Err(());
    }
    let mut data = Vec::with_capacity(expected + 1);
    let mut decoder = flate2::read::ZlibDecoder::new(bytes.as_slice());
    (&mut decoder)
        .take(expected as u64 + 1)
        .read_to_end(&mut data)
        .map_err(|_| ())?;
    if data.len() != expected || decoder.total_in() != study.bytes as u64 {
        return Err(());
    }
    Ok(data)
}

#[cfg(target_arch = "wasm32")]
async fn download(
    study: &Study,
    slot: &std::rc::Weak<Download>,
) -> Result<Vec<u8>, wasm_bindgen::JsValue> {
    use wasm_bindgen::JsCast;
    use wasm_bindgen_futures::JsFuture;
    let url = format!("anatomy/volumes/{}", study.file);
    let response = JsFuture::from(web_sys::window().unwrap().fetch_with_str(&url))
        .await?
        .dyn_into::<web_sys::Response>()?;
    if !response.ok() || slot.strong_count() == 0 {
        return Err("CT unavailable".into());
    }
    let buffer = JsFuture::from(response.array_buffer()?).await?;
    let compressed = js_sys::Uint8Array::new(&buffer);
    if compressed.length() as usize != study.bytes || slot.strong_count() == 0 {
        return Err("Unexpected CT response".into());
    }
    decode(study, compressed.to_vec()).map_err(|_| "Invalid CT".into())
}

const THORAX: usize = 1;
// The native harness only links the raw study; flate2 is a web dependency.
const DEFAULT_STUDY: usize = if cfg!(target_arch = "wasm32") {
    THORAX
} else {
    0
};
// Screen horizontal, screen vertical, slice axis, in radiological convention.
const AXES: [[usize; 3]; 3] = [[0, 1, 2], [0, 2, 1], [1, 2, 0]];
const PLANES: [&str; 3] = ["Axial", "Coronal", "Sagittal"];
const WINDOWS: [(&str, i32, i32); 3] = [
    ("Soft tissue", 400, 50),
    ("Bones", 1800, 450),
    ("Lung", 1500, -500),
];

fn hu(value: u8) -> i32 {
    let code = i32::from(value);
    match code {
        0..=32 => -1024 + code * 27,
        33..=192 => -160 + (code - 32) * 3,
        _ => 320 + (code - 192) * 24,
    }
}

fn voxel(data: &[u8], size: [usize; 3], [x, y, z]: [usize; 3]) -> u8 {
    data[x + size[0] * (y + size[1] * z)]
}

pub(super) struct Volumes {
    pub active: bool,
    pub(super) fullscreen: bool,
    study: &'static Study,
    picking: bool,
    download: Option<Rc<Download>>,
    images: [scan::Slice; 3],
    cursor: [usize; 3],
    plane: usize,
    width: i32,
    level: i32,
    marker: bool,
    colours: bool,
    detailed: bool,
    mobile_jump: u32,
    search: TextEdit,
}

impl Default for Volumes {
    fn default() -> Self {
        Self {
            active: false,
            fullscreen: false,
            study: &STUDIES[DEFAULT_STUDY],
            picking: false,
            download: None,
            images: std::array::from_fn(|_| scan::Slice::default()),
            cursor: [0; 3],
            plane: 0,
            width: WINDOWS[0].1,
            level: WINDOWS[0].2,
            marker: false,
            colours: false,
            detailed: false,
            mobile_jump: 0,
            search: TextEdit::new(""),
        }
    }
}

impl Volumes {
    fn data(&self) -> Option<&[u8]> {
        self.download.as_ref()?.get()?.as_deref().ok()
    }

    fn select(&mut self, study: &'static Study) {
        self.picking = false;
        if study.file == self.study.file
            && self
                .download
                .as_ref()
                .is_some_and(|d| !matches!(d.get(), Some(Err(_))))
        {
            return;
        }
        self.study = study;
        self.search = TextEdit::new("");
        self.plane = study.plane;
        self.marker = false;
        let thorax = study.file == STUDIES[THORAX].file;
        (_, self.width, self.level) = WINDOWS[if thorax { 0 } else { study.preset }];
        self.cursor = if thorax {
            study.points.iter().find(|p| p.0 == "Heart").unwrap().1
        } else if study.file == STUDIES[0].file {
            [112, 100, 98]
        } else {
            study.points[0].1
        };
        // Only this selection owns its result. Late responses cannot replace a newer study.
        let download_slot = self.download.insert(Rc::default());
        #[cfg(target_arch = "wasm32")]
        {
            let slot = Rc::downgrade(download_slot);
            wasm_bindgen_futures::spawn_local(async move {
                let result = download(study, &slot).await.map_err(|_| ());
                if let Some(slot) = slot.upgrade() {
                    let _ = slot.set(result);
                }
            });
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../apps/web/anatomy/volumes")
                .join(study.file);
            let data = std::fs::read(path)
                .ok()
                .filter(|bytes| bytes.len() == study.size.iter().product::<usize>())
                .ok_or(());
            let _ = download_slot.set(data);
        }
    }

    fn axis(&self) -> usize {
        AXES[self.plane][2]
    }

    fn slice(&mut self, n: f32) {
        let axis = self.axis();
        let next = (n.round() as usize).min(self.study.size[axis] - 1);
        if self.cursor[axis] != next {
            self.cursor[axis] = next;
            self.marker = false;
        }
    }

    fn step(&mut self, delta: i32) {
        self.slice(self.cursor[self.axis()] as f32 + delta as f32);
    }

    fn locate(&mut self, point: [usize; 3]) {
        self.cursor = point;
        self.marker = true;
    }

    fn landmark(&mut self, point: [usize; 3]) {
        self.locate(point);
        self.mobile_jump = self.mobile_jump.wrapping_add(1);
    }
}

fn activate(s: &mut AppState, study: &'static Study) {
    let b = &mut s.body;
    b.resources = false;
    b.listing = false;
    b.question = None;
    b.phone = Default::default();
    b.volumes.active = true;
    b.volumes.fullscreen = false;
    b.volumes.select(study);
}

pub(super) fn open(s: &mut AppState) {
    activate(s, s.body.volumes.study);
}

pub(super) fn find(query: &str) -> Vec<(&'static str, usize, usize)> {
    let query = query.trim().to_lowercase();
    let mut results = Vec::new();
    for (i, study) in STUDIES.iter().enumerate() {
        for (j, &(name, _)) in study.points.iter().enumerate() {
            if name.to_lowercase().contains(&query) {
                results.push((name, i, j));
            }
        }
    }
    results
}

pub(super) fn study_title(index: usize) -> &'static str {
    STUDIES[index].title
}

pub(super) fn jump(s: &mut AppState, study: usize, landmark: usize) {
    let Some(study) = STUDIES.get(study) else {
        return;
    };
    let Some(&(_, point)) = study.points.get(landmark) else {
        return;
    };
    activate(s, study);
    let v = &mut s.body.volumes;
    v.search = TextEdit::new("");
    v.landmark(point);
}

pub(super) fn key(b: &mut Body, k: &Key) -> bool {
    let v = &mut b.volumes;
    if !v.active {
        return false;
    }
    match k {
        Key::Escape if v.picking => v.picking = false,
        Key::Escape if v.fullscreen => v.fullscreen = false,
        _ if v.picking => return false,
        Key::Up | Key::Left => v.step(-1),
        Key::Down | Key::Right => v.step(1),
        Key::Text(t) if t.eq_ignore_ascii_case("a") => v.plane = 0,
        Key::Text(t) if t.eq_ignore_ascii_case("c") => v.plane = 1,
        Key::Text(t) if t.eq_ignore_ascii_case("s") => v.plane = 2,
        Key::Text(t) if t.eq_ignore_ascii_case("f") => v.fullscreen = !v.fullscreen,
        _ => return false,
    }
    true
}

pub(super) fn view(s: &AppState, cx: &mut Cx<AppState>, w: f32, h: f32) -> El {
    let v = &s.body.volumes;
    let mut root = el().size(w, h).fill(BG);
    if v.picking {
        return root.child(v.picker(w, h));
    }
    if v.download.as_ref().and_then(|d| d.get()).is_none() {
        cx.wake_at_unix(cx.unix_ms() + 100);
    }
    let sidebar = !v.fullscreen && w >= 910. && h >= 345.;
    let pad = if v.fullscreen {
        0.
    } else if sidebar {
        20.
    } else {
        8.
    };
    let side = (w * 0.23).clamp(280., 340.);
    let width = (w - pad * 2. - if sidebar { side + 15. } else { 0. }).max(1.);
    let top = if v.fullscreen {
        0.
    } else {
        v.header_height(width)
    };
    let bottom = if sidebar && h > 520. { 42. } else { 6. };
    let mut height = (h - top - bottom - 36.).max(122.);
    if !sidebar && !v.fullscreen {
        height = height.min(width * 1.12).min((h * 0.55).max(155.));
    }
    let mut main = col().w(width);
    if !v.fullscreen {
        main = main.child(v.header(width));
    }
    main = main.child(v.panel(width, height)).child(v.scrubber(width));
    if sidebar {
        root = root.child(v.sidebar(w - pad - side, side, h - bottom - 4.));
    } else if !v.fullscreen {
        main = main.child(
            v.details(width - 28., true)
                .padding(14.)
                .w(width)
                .radius(16.)
                .fill(PANEL),
        );
    }
    if sidebar || v.fullscreen {
        root.child(main.absolute(pad, 0.))
    } else {
        root.child(scrollable(
            format!("ct-mobile-{}", v.mobile_jump),
            col()
                .absolute(pad, 0.)
                .size(width, h)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(main),
        ))
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[test]
fn ct_catalog_matches_assets_and_landmarks() {
    let dir =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../apps/web/anatomy/volumes");
    let mut total = 0;
    for (index, study) in STUDIES.iter().enumerate() {
        let bytes = std::fs::read(dir.join(study.file)).unwrap();
        assert_eq!(bytes.len(), study.bytes, "{}", study.file);
        assert!(bytes.len() < 20_000_000);
        if index == 0 {
            assert_eq!(bytes.len(), study.size.iter().product::<usize>());
        } else {
            total += bytes.len();
            assert!(
                bytes.ends_with(&study.adler.to_be_bytes()),
                "{}",
                study.file
            );
        }
        assert!(study.preset < WINDOWS.len() && study.plane < AXES.len());
        assert!(!study.points.is_empty());
        for &(name, point) in study.points {
            assert!(
                point.into_iter().zip(study.size).all(|(p, n)| p < n),
                "{}: {name}",
                study.file
            );
        }
    }
    assert!(total < 60_000_000);
}
