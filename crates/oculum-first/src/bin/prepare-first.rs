//! Makes the first download from the home survey:
//!   prepare-first SURVEY.mesh OUT_DIR
//! writes OUT_DIR/survey-home.mesh (compact form) and OUT_DIR/poster.jpg, and prints where the
//! poster sits in the view, as left, top, width and height in view heights from the centre top.
#[cfg(not(target_arch = "wasm32"))]
fn main() {
    use oculum_first::{LAYERS, Scene, View, compact};
    use std::{fs, io::Read, io::Write, path::PathBuf};

    let args: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    let [source, out] = args.as_slice() else {
        eprintln!("usage: prepare-first SURVEY.mesh OUT_DIR");
        std::process::exit(2);
    };
    let mut data = Vec::new();
    flate2::read::GzDecoder::new(fs::File::open(source).expect("survey"))
        .read_to_end(&mut data)
        .expect("a gzip file");
    let small = compact::pack(&data, LAYERS.len() - 1).expect("a valid survey");
    let mut file = flate2::GzBuilder::new().mtime(0).write(
        fs::File::create(out.join("survey-home.mesh")).expect("output"),
        flate2::Compression::best(),
    );
    file.write_all(&small).expect("write");
    file.finish().expect("write");

    // Drawn at twice the size, then averaged, so the outline is smooth.
    let mut scene = Scene::default();
    scene.input = small;
    scene.prepare().expect("a drawable survey");
    let (w, h) = (1200, 1920);
    scene.draw(w, h, &View::home(false)).expect("a picture");
    let (w, h) = (w / 2, h / 2);
    // JPEG has no transparency. The page keeps the lighter of poster and background, so the
    // translucent skin is mixed with the background here and the surroundings stay black.
    let ground = [27., 29., 32.];
    let mut rgb = vec![0u8; w * h * 3];
    let (mut lo, mut hi) = ([w, h], [0, 0]);
    for y in 0..h {
        for x in 0..w {
            let mut sum = [0f32; 3];
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let p = &scene.rgba[((y * 2 + dy) * w * 2 + x * 2 + dx) * 4..][..4];
                let a = f32::from(p[3]) / 255.;
                if p[3] > 0 {
                    for c in 0..3 {
                        sum[c] += (f32::from(p[c]) * a + ground[c] * (1. - a)) * 0.25;
                    }
                }
            }
            if sum.iter().any(|v| *v > 0.) {
                (lo, hi) = ([lo[0].min(x), lo[1].min(y)], [hi[0].max(x + 1), hi[1].max(y + 1)]);
            }
            rgb[(y * w + x) * 3..][..3].copy_from_slice(&sum.map(|v| v.round() as u8));
        }
    }
    let (cw, ch) = (hi[0] - lo[0], hi[1] - lo[1]);
    let crop: Vec<u8> = (lo[1]..hi[1])
        .flat_map(|y| rgb[(y * w + lo[0]) * 3..(y * w + hi[0]) * 3].to_vec())
        .collect();
    jpeg_encoder::Encoder::new_file(out.join("poster.jpg"), 72)
        .expect("output")
        .encode(&crop, cw as u16, ch as u16, jpeg_encoder::ColorType::Rgb)
        .expect("write");
    let unit = |v: f32| v / h as f32;
    println!(
        "{:.5} {:.5} {:.5} {:.5}",
        unit(lo[0] as f32 - w as f32 / 2.), unit(lo[1] as f32), unit(cw as f32), unit(ch as f32)
    );
}

#[cfg(target_arch = "wasm32")]
fn main() {}
