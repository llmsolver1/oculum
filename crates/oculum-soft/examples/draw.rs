//! Draws packs of the atlas without a browser, to look at and to time.
//!     cargo run --release -p oculum-soft --example draw -- OUT.png LAYERS [yaw] [y] [half] [cut axis] [cut at] [name]
//! LAYERS: numbers of layers of the catalogue, such as `0` or `3,4,5`. `name`: only parts with it.
use oculum_mesh::MODELS;
use oculum_soft::*;
use std::{io::Read, time::Instant};

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let num = |i: usize, or: f32| a.get(i).and_then(|v| v.parse().ok()).unwrap_or(or);
    let catalogue: serde_json::Value = serde_json::from_str(oculum_mesh::CATALOG).unwrap();
    let parts = catalogue["parts"].as_array().unwrap();
    let layers: Vec<u64> = a[1].split(',').map(|v| v.parse().unwrap()).collect();
    let (axis, at) = (num(5, 0.), num(6, 0.));
    let name = a.get(7).map(|n| n.to_lowercase());
    let unzip = |path: &str| {
        let mut out = vec![];
        flate2::read::GzDecoder::new(&std::fs::read(format!("apps/web/{path}")).unwrap()[..]).read_to_end(&mut out).unwrap();
        out
    };
    let paint = |layer: u64, name: &str| match layer {
        0 => 0xf4deb5,
        1 if ["tendon", "aponeurosis", "retinaculum", "fascia of", "expansion", "ligament", "linea alba", "iliotibial"].iter().any(|k| name.contains(k)) => 0xe7d8c5,
        1 => 0xd56855, 2 => 0xb9cbd5, 3 => 0xe54940, 4 => 0x659ee0, 5 => 0xc26559, 6 => 0xf2c85b, 7 => 0xd98b86,
        8 if name.contains("liver") => 0x983f38, 8 => 0xe8996e, 9 => 0xbc6853, 10 => 0xda9862, 11 => 0x5f9a5a, _ => 0xcf8061,
    };
    let mut colors = vec![0; parts.len() + 1];
    for (i, p) in parts.iter().enumerate() {
        let (layer, title) = (p["layer"].as_u64().unwrap(), p["name"].as_str().unwrap().to_lowercase());
        if layers.contains(&layer) && name.as_ref().is_none_or(|n| title.contains(n.as_str())) {
            colors[i + 1] = paint(layer, &title) | if axis != 0. { SECTION } else { 0 };
        }
    }
    let n = colors.len();
    colors.resize(2 * n, 1f32.to_bits());
    let cpu = || std::fs::read_to_string("/proc/thread-self/schedstat").unwrap().split(' ').next().unwrap().parse::<f64>().unwrap() / 1e6;
    let began = Instant::now();
    let packs: Vec<Pack> = MODELS.iter().filter(|m| layers.contains(&(m.layer as u64)) && m.primary).map(|m| {
        let files: Vec<Vec<u8>> = m.files().iter().map(|f| unzip(f.mesh.path)).collect();
        let (mut data, layout) = m.join(&files).unwrap();
        m.rebase(&mut data).unwrap();
        Pack::new(data, layout)
    }).collect();
    // The level between, which the page shows while the full models are on their way.
    let packs = if std::env::var("LEVEL").is_ok_and(|l| l == "middle") {
        oculum_mesh::MIDDLE.iter().map(|m| {
            let data = unzip(m.2);
            let layout = oculum_mesh::survey(&data, parts.len()).unwrap();
            Pack::new(data, layout)
        }).collect()
    } else {
        packs
    };
    println!("unpacked in {:?}", began.elapsed());
    let size = [1440, 900];
    let mut view = [0.; 24];
    (view[1], view[3], view[4], view[6], view[7], view[8], view[14], view[15]) = (num(3, 0.88), num(4, 1.02), num(2, 0.), 1.6, at, axis, 1., 1.);
    let organ = if num(4, 1.02) < 0.2 { 1. } else { 0. };
    let mut sum = vec![];
    for sample in 1..=4u32 {
        let shift = [[0., 0.], [0.25, -0.375], [-0.375, 0.125], [0.125, 0.375]][sample as usize - 1];
        let job = Job { size, view, mood: [0.25, 0.08, 0.06, organ], slope: [0.; 3], colors: colors.clone(), dimmed: vec![], vignette: 0.1, contrast: [0.; 4], irises: vec![], cutout: false, veil: false, shift, sample };
        let spans = packs.iter().enumerate().flat_map(|(i, p)| p.layout.draws.iter().filter(|d| colors[d.0] != 0).map(move |d| Span { pack: i, part: d.0, indices: d.1.clone() })).collect();
        let mut painter = Painter::new(job, spans);
        let (mut longest, began, used) = (0f32, Instant::now(), cpu());
        let mut slice = Instant::now();
        while painter.step(|i| packs.get(i), || slice.elapsed().as_secs_f32() > 0.012) < 1. {
            longest = longest.max(slice.elapsed().as_secs_f32());
            slice = Instant::now();
        }
        println!("sample {sample}: {} triangles in {:?}, {:.0} ms of computing, longest step {:.1} ms", painter.triangles(), began.elapsed(), cpu() - used, longest * 1e3);
        {
            // Muscle in front of the two halves of the sheath of the rectus: x 11 to 58 mm beside the middle, 0.93 to 1.21 m high.
            let ids = painter.ids([size[0] as u32, size[1] as u32]);
            let scale = size[1] as f32 / (2. * view[3]);
            let (mut red, mut all, mut holes) = (0, 0, 0);
            for (i, id) in ids.iter().enumerate() {
                let (x, y) = ((((i % size[0]) as f32 + 0.5) - size[0] as f32 / 2.) / scale, view[1] - ((i / size[0]) as f32 + 0.5 - size[1] as f32 / 2.) / scale);
                if (0.011..0.058).contains(&x.abs()) && (0.93..1.21).contains(&y) {
                    all += 1;
                    holes += usize::from(*id == 0);
                    red += usize::from(colors[*id as usize] & 0xffffff == 0xd56855);
                }
            }
            println!("sheath, sample {sample}: {red} of {all} pixels are muscle, {holes} holes, {:.1} mm2", red as f32 / scale / scale * 1e6);
        }
        if sample == 1 {
            // Muscle alone in the white of tendons, and tendons that have fallen apart.
            let ids = painter.ids([size[0] as u32, size[1] as u32]);
            let white = |i: usize| ids[i] > 0 && colors[ids[i] as usize] & 0xffffff == 0xe7d8c5;
            let red = |i: usize| ids[i] > 0 && colors[ids[i] as usize] & 0xffffff == 0xd56855;
            let w = size[0];
            let lone = (w + 1..ids.len() - w - 1).filter(|&i| red(i) && [i - w - 1, i - w, i - w + 1, i - 1, i + 1, i + w - 1, i + w, i + w + 1].iter().filter(|&&n| white(n)).count() >= 5).count();
            let mut seen = vec![false; ids.len()];
            let mut pieces = std::collections::BTreeMap::<u16, usize>::new();
            for start in 0..ids.len() {
                if seen[start] || !white(start) {
                    continue;
                }
                *pieces.entry(ids[start]).or_default() += 1;
                let mut open = vec![start];
                while let Some(i) = open.pop() {
                    if std::mem::replace(&mut seen[i], true) {
                        continue;
                    }
                    let (x, y) = (i % w, i / w);
                    for (a, b) in (-1..=1).flat_map(|a: isize| (-1..=1).map(move |b: isize| (a, b))) {
                        if let (Some(x), Some(y)) = (x.checked_add_signed(a).filter(|x| *x < w), y.checked_add_signed(b).filter(|y| *y < size[1])) && ids[y * w + x] == ids[start] && !seen[y * w + x] {
                            open.push(y * w + x);
                        }
                    }
                }
            }
            println!("muscle alone in tendon: {lone} pixels; tendons and bands: {} visible in {} pieces, {} pixels", pieces.len(), pieces.values().sum::<usize>(), (0..ids.len()).filter(|&i| white(i)).count());
        }
        blend(&mut sum, &painter.rgba, sample);
    }
    let mut png = png::Encoder::new(std::fs::File::create(&a[0]).unwrap(), size[0] as u32, size[1] as u32);
    png.set_color(png::ColorType::Rgba);
    png.set_depth(png::BitDepth::Eight);
    png.write_header().unwrap().write_image_data(&sum).unwrap();
}
