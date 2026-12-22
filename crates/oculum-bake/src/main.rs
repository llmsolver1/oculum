//! Builds the mesh scenes. `cargo run -p oculum-bake -- help`
mod cache;
mod field;
mod image;
mod import;
mod knee;
mod nrrd;
mod solid;
mod surface;
mod view;

use oculum_scene::math::{V3, v3};
use std::fs;

fn colour(label: i16) -> Option<[u8; 3]> {
    Some(match label {
        0 => return None,
        9 => [225, 200, 90],
        12..=30 => [200, 70, 70],
        31..=49 => [235, 235, 225],
        61..=69 => [250, 230, 30],
        71 | 73..=75 => [255, 40, 30],
        72 | 77 | 78 => [50, 110, 255],
        81 | 82 => [80, 230, 230],
        83..=86 => [150, 150, 255],
        95..=98 => [225, 190, 140],
        _ => [255, 0, 255],
    })
}

/// Slices of the MRI with the labels drawn over the right half of each pair.
fn slices(dir: &str, out: &str) {
    let mri = nrrd::read(&fs::read(format!("{dir}/I.nrrd")).unwrap()).unwrap();
    let seg = nrrd::read(&fs::read(format!("{dir}/seg.nrrd")).unwrap()).unwrap();
    println!("mri {:?} {:?} {:?} {}", mri.size, mri.step, mri.origin, mri.space);
    println!("seg {:?} {:?} {:?} {}", seg.size, seg.step, seg.origin, seg.space);
    let at = |v: &nrrd::Volume, p: [f32; 3]| -> i16 {
        let i: [i64; 3] = std::array::from_fn(|a| ((p[a] - v.origin[a]) / v.step[a][a]).round() as i64);
        if (0..3).any(|a| i[a] < 0 || i[a] >= v.size[a] as i64) {
            return 0;
        }
        v.data[i[0] as usize + v.size[0] * (i[1] as usize + v.size[1] * i[2] as usize)]
    };
    // LPS millimetres: axial at six heights, sagittal and coronal at six positions each.
    let s = 280;
    let mm = |i: usize| (i as f32 + 0.5) * 0.5 - 70.;
    let mut img = image::Rgb::new(s * 6, s * 6);
    for (col, c) in [-50f32, -30., -14., 0., 20., 45.].into_iter().enumerate() {
        for y in 0..s {
            for x in 0..s {
                let views = [[mm(x), mm(y), c], [c * 0.7, mm(x), -mm(y)], [mm(x), c * 0.6, -mm(y)]];
                for (row, p) in views.into_iter().enumerate() {
                    let g = (f32::from(at(&mri, p)) / 5.).clamp(0., 255.) as u8;
                    img.set(col * s + x, row * 2 * s + y, [g, g, g]);
                    let l = colour(at(&seg, p)).map_or([g, g, g], |c| c.map(|c| (c as f32 * 0.75 + g as f32 * 0.25) as u8));
                    img.set(col * s + x, (row * 2 + 1) * s + y, l);
                }
            }
        }
    }
    img.save(out);
}

/// MRI slices in scene axes with a 10 mm ruler: axial `y:..`, sagittal `x:..`, coronal `z:..`.
fn zoom(scan: &str, out: &str, cuts: &[&str]) {
    let a = knee::atlas::Atlas::open(scan);
    let s = 560;
    let pics: Vec<_> = cuts.iter().map(|c| {
        let (axis, v) = c.split_once(':').expect("axis:value");
        let v: f32 = v.parse().unwrap();
        let mut img = image::Rgb::new(s, s);
        for y in 0..s {
            for x in 0..s {
                let (h, t) = ((x as f32 / s as f32 - 0.5) * 140., (0.5 - y as f32 / s as f32) * 140.);
                let p = match axis { "y" => v3(h, v, t), "x" => v3(v, t, h), _ => v3(h, t, v) };
                let g = (a.mri_at(p) / 3.2).clamp(0., 255.) as u8;
                let tick = |q: f32| (q / 10. - (q / 10.).round()).abs() < 0.012;
                let zero = h.abs() < 0.2 || t.abs() < 0.2;
                img.set(x, y, if zero { [90, 200, 90] } else if tick(h) || tick(t) { [g / 2 + 30, g / 2 + 30, g / 2 + 60] } else { [g, g, g] });
            }
        }
        img
    }).collect();
    view::sheet(&pics, 3).save(out);
}

/// The anatomy, layer by layer.
fn look(scan: &str, body: &str, out: &str) {
    let a = knee::atlas::Atlas::open(scan);
    let b = knee::bones::Bones::build(&a, body);
    let t = knee::tissue::Tissue::build(&a, &b);
    let mesh = |s: &solid::Solid, h: f32| s.mesh(h, 0.1);
    let mut layers: Vec<(usize, surface::Mesh, [f32; 3])> = vec![];
    for s in [&b.femur, &b.tibia, &b.fibula, &b.patella] {
        layers.push((0, mesh(s, 1.), [0.78, 0.66, 0.48]));
    }
    for c in t.cartilage.values() {
        layers.push((0, mesh(&c.solid, 0.7), [0.72, 0.78, 0.86]));
    }
    for (k, s) in &t.solids {
        let (l, c) = match *k {
            k if k.starts_with("meniscus") => (0, [0.35, 0.62, 0.62]),
            "fat-pad" => (2, [0.85, 0.68, 0.25]),
            "extensor" => (1, [0.88, 0.85, 0.75]),
            k if k.contains("tendon") || k.contains("tract") => (1, [0.85, 0.82, 0.72]),
            "saphenous-vein" => (1, [0.15, 0.2, 0.5]),
            _ => (2, [0.5, 0.12, 0.1]),
        };
        layers.push((l, mesh(s, 1.), c));
    }
    for (k, s) in &t.bands {
        if matches!(*k, "quadriceps-tendon" | "patellar-tendon") {
            continue;
        }
        let c = match *k {
            k if k.contains("artery") => [0.65, 0.08, 0.06],
            k if k.contains("vein") => [0.15, 0.2, 0.5],
            k if k.contains("nerve") => [0.85, 0.75, 0.2],
            _ => [0.88, 0.85, 0.75],
        };
        let f: solid::Solid = s.field(0.6).into();
        layers.push((usize::from(!matches!(*k, "acl" | "pcl" | "lcl" | "mcl")), mesh(&f, 0.6), c));
    }
    layers.push((3, mesh(&t.deep, 1.4), [0.75, 0.6, 0.55]));
    layers.push((4, mesh(&t.skin, 1.6), [0.72, 0.5, 0.4]));
    let bad: Vec<_> = layers.iter().filter(|l| l.1.open_edges() > 0).map(|l| (l.0, l.1.open_edges())).collect();
    println!("{} surfaces, {} triangles, open: {bad:?}", layers.len(), layers.iter().map(|l| l.1.f.len()).sum::<usize>());
    let mut pics = vec![];
    for (lo, hi) in [(0, 0), (0, 2), (4, 4)] {
        let items: Vec<_> = layers.iter().filter(|l| l.0 >= lo && l.0 <= hi).map(|(_, m, c)| view::Item::new(m, *c)).collect();
        for d in [V3::Z, v3(0.9, 0.2, 0.7), v3(-0.9, 0.2, 0.7), -V3::Z] {
            pics.push(view::picture(&items, d, V3::Y, V3::ZERO, if hi == 0 { 130. } else { 262. }, 460, 560));
        }
    }
    view::sheet(&pics, 4).save(out);
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["slices", dir, out] => slices(dir, out),
        ["zoom", scan, out, ref cuts @ ..] => zoom(scan, out, cuts),
        ["look", scan, body, out] => look(scan, body, out),
        _ => println!("slices <atlas dir> <out.png>"),
    }
}
