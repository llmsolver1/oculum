//! The start page (apps/web/index.html) shows the logo and the body where the app will draw them.
//! These tests make its pictures from the app itself and fail when the app's first view changes.
//! Then make them anew, look at them, and commit them:
//!     OCULUM_WRITE_START=1 cargo test -p oculum --lib start_tests
//!     bun scripts/start-pictures.ts
//!     bun scripts/start-logos.ts DIR
use super::*;

mod woff2;

use serde_json::{Value, json};
use std::{io::Read, path::PathBuf};

fn folder() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../apps/web/start")
}
fn writes() -> bool {
    std::env::var_os("OCULUM_WRITE_START").is_some()
}
fn first_view(variant: u8) -> AppState {
    let mut s = AppState::new();
    s.body.set_variant(variant);
    s
}

/// Around the logo, in points from its corner.
const EDGE: f32 = 4.;

/// Where the app has its logo in a window. Its pictures come from the app in a browser
/// (scripts/start-logos.ts), and scripts/startpage.ts compares them there.
fn logo(w: f32) -> [f32; 4] {
    let size = (w, 90.);
    // Without them another font would silently take their place.
    let fonts: Vec<&'static [u8]> = crate::FONTS.iter().map(|f| &*woff2::unpack(f).leak()).collect();
    let mut rt = rune::Runtime::with_text(
        AppState::new(),
        |s: &AppState, cx: &mut Cx<AppState>| el().w_full().h_full().child(atlas::top_bar_alone(s, cx.window_size().0)),
        size,
        rune::Env::new(true, 1.),
        rune::text::TextSystem::new(&fonts, ("Geist", "ui-monospace")),
    );
    rt.frame(1. / 60.);
    rt.settle_all();
    rt.frame(1. / 60.);
    let brand = rt.elements().into_iter().find(|e| e.label.as_deref().is_some_and(|l| l.starts_with("OCULUM"))).expect("the logo").rect;
    // On whole points, or the page would blur it.
    let [left, top] = [0, 1].map(|i| (brand[i] - EDGE).floor());
    [left, top, (brand[0] + brand[2] + EDGE).ceil() - left, (brand[1] + brand[3] + EDGE).ceil() - top]
}

/// Where everything is, by the width of the window: `from` this width on.
fn places() -> Value {
    let mut out: Vec<Value> = vec![];
    let s = first_view(0);
    for w in 320..2600 {
        let (w, h) = (w as f32, 800.);
        let [x, y, _, half, yaw, pitch, px, py] = s.body.camera(w, h);
        assert_eq!([x, y, yaw, pitch, px], [0., 0.88, 0., 0., 0.]);
        assert_eq!(s.body.camera(w, 500.)[3..], s.body.camera(w, h)[3..], "the height does not matter");
        let row = json!({
            "half": (f64::from(half) * 1e4).round() / 1e4, "drop": (f64::from(-py / 2.) * 1e4).round() / 1e4,
            "logo": if w < 760. { "phone" } else { "wide" }, "x": (atlas::logo_corner(w)[0] - EDGE).floor(), "y": (atlas::logo_corner(w)[1] - EDGE).floor(),
        });
        if out.last().is_none_or(|last| last["at"] != row) {
            out.push(json!({ "from": w, "at": row }));
        }
    }
    Value::Array(out)
}

/// Height and width of the body pictures, in pixels and in metres of the body.
const PICTURE: [usize; 2] = [1800, 744];
const HALF: f32 = 1.02;

fn body(variant: u8, scale: usize, samples: usize) -> ([usize; 2], Vec<u8>) {
    let s = first_view(variant);
    let choice = choice::of(&s.body);
    let mut data = vec![];
    let file = folder().join("../anatomy/survey-home.mesh");
    flate2::read::GzDecoder::new(std::fs::File::open(file).unwrap()).read_to_end(&mut data).unwrap();
    let layout = oculum_mesh::survey(&data, catalog().parts.len()).unwrap();
    let spans: Vec<_> = layout.draws.iter()
        .filter(|(id, _)| choice.colors[*id] != 0)
        .map(|(id, range)| oculum_soft::Span { pack: 0, part: *id, indices: range.clone() })
        .collect();
    assert!(spans.len() > 200, "{} parts", spans.len());
    let pack = oculum_soft::Pack::new(data, layout);
    let [h, w] = PICTURE.map(|v| v / scale);
    let mut view = [0f32; 24];
    (view[1], view[3], view[6], view[14], view[15], view[22], view[23]) = (0.88, HALF, w as f32 / h as f32, 1., s.body.bone_opacity, f32::from(variant), 1.);
    let mut dimmed = choice.dimmed.clone();
    dimmed.sort_unstable();
    let mut sum = vec![0f32; w * h * 4];
    let shifts = [[0., 0.], [0.25, -0.375], [-0.375, 0.125], [0.125, 0.375]];
    for (i, shift) in shifts.into_iter().take(samples).enumerate() {
        let job = oculum_soft::Job {
            size: [w, h], view, mood: choice.mood, slope: [0.; 3], colors: choice.colors.clone(), dimmed: dimmed.clone(), irises: vec![],
            vignette: 0., contrast: [0.; 4], cutout: true, veil: true, shift, sample: i as u32 + 1,
        };
        let mut painter = oculum_soft::Painter::new(job, spans.clone());
        while painter.step(|_| Some(&pack), || false) < 1. {}
        for (at, p) in painter.rgba.as_chunks::<4>().0.iter().enumerate() {
            // The darker border of the app's picture, for a window of 16 to 10.
            let [x, y] = [(at % w) as f32 * 2. / w as f32 - 1., (at / w) as f32 * 2. / h as f32 - 1.];
            let shade = 1. - 0.15 * ((x * view[6] / 1.6).powi(2) + y * y);
            let a = f32::from(p[3]) / 255.;
            for c in 0..3 {
                sum[at * 4 + c] += f32::from(p[c]) * shade * a / samples as f32;
            }
            sum[at * 4 + 3] += a / samples as f32;
        }
    }
    let pixels = sum.as_chunks::<4>().0.iter().flat_map(|p| {
        let a = p[3].max(1e-6);
        [p[0] / a, p[1] / a, p[2] / a, p[3] * 255.].map(|v| (v + 0.5) as u8)
    }).collect();
    ([w, h], pixels)
}
/// First and last pixel of the body in some rows, as shares of the picture.
fn outline([w, h]: [usize; 2], rgba: &[u8]) -> Vec<[f64; 2]> {
    let solid = |x: usize, y: usize| rgba[(y * w + x) * 4 + 3] > 20;
    (1..24).filter_map(|i| {
        let y = h * i / 24;
        // The shadow of the feet is no outline.
        let left = (0..w).find(|&x| solid(x, y))?;
        let right = (0..w).rfind(|&x| solid(x, y))?;
        (y < h * 90 / 100).then_some([left, right + 1].map(|x| (x as f64 / w as f64 * 1e4).round() / 1e4))
    }).collect()
}

fn png(name: &str, [w, h]: [usize; 2], rgba: &[u8]) {
    let file = std::fs::File::create(folder().join(name)).unwrap();
    let mut png = png::Encoder::new(file, w as u32, h as u32);
    png.set_color(png::ColorType::Rgba);
    png.set_compression(png::Compression::High);
    png.write_header().unwrap().write_image_data(rgba).unwrap();
}

#[test]
fn the_start_page_shows_logo_and_body_where_the_app_does() {
    let [wide, phone] = [1280., 390.].map(|w| {
        let area = logo(w);
        assert_eq!([area[0], area[1]], atlas::logo_corner(w).map(|v| (v - EDGE).floor()), "{w}");
        area
    });
    let outlines = [0, 1].map(|v| { let (size, rgba) = body(v, 3, 1); outline(size, &rgba) });
    let now = json!({
        "places": places(),
        "logos": { "wide": [wide[2], wide[3]], "phone": [phone[2], phone[3]] },
        "body": { "half": 1.02, "aspect": 0.41333, "outlines": outlines },
    });
    let file = folder().join("start.json");
    if writes() {
        for (v, name) in ["male", "female"].into_iter().enumerate() {
            let (size, rgba) = body(v as u8, 1, 4);
            png(&format!("{name}.png"), size, &rgba);
        }
        std::fs::write(&file, serde_json::to_string_pretty(&now).unwrap() + "\n").unwrap();
        return;
    }
    let kept: Value = serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap();
    let hint = "the first view has changed: see the top of start_tests.rs";
    assert_eq!(kept["places"], now["places"], "{hint}");
    assert_eq!(kept["logos"], now["logos"], "{hint}");
    // The outline within one pixel of a window 800 points high.
    for (a, b) in [0, 1].into_iter().flat_map(|v| {
        let rows = |j: &Value| -> Vec<f64> { j["body"]["outlines"][v].as_array().unwrap().iter().flat_map(|r| r.as_array().unwrap().iter().map(|x| x.as_f64().unwrap())).collect() };
        let (a, b) = (rows(&kept), rows(&now));
        assert_eq!(a.len(), b.len(), "{hint}");
        a.into_iter().zip(b)
    }) {
        assert!((a - b).abs() * 800. * PICTURE[1] as f64 / PICTURE[0] as f64 <= 1., "{a} {b}: {hint}");
    }
}
