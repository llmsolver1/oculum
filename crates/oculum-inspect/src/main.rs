//! `oculum-inspect SCENE.osc SCRIPT.json [--steps a,b] [--story] [--sketch OUT.png] [--fps 2] [--size 320x220]`
//! See the README.
mod raster;
mod rules;
mod story;

use oculum_scene::{Scene, Script};
use rayon::prelude::*;
use std::time::Instant;

fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(2);
    }
}

fn run() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let value = |k: &str| args.iter().position(|a| a == k).and_then(|i| args.get(i + 1)).cloned();
    let flag = |k: &str| args.iter().any(|a| a == k);
    let [scene, script] = [0, 1].map(|i| args.get(i).cloned().ok_or("usage: oculum-inspect SCENE.osc SCRIPT.json [--steps a,b] [--story] [--sketch OUT.png] [--fps 2] [--size 320x220]"));
    let scene = Scene::read(&std::fs::read(scene?).map_err(|e| e.to_string())?)?;
    let script = Script::parse(&std::fs::read_to_string(script?).map_err(|e| e.to_string())?)?;
    let wanted: Vec<usize> = match value("--steps") {
        Some(s) => s.split(',').map(|k| script.step(k).ok_or(format!("no step `{k}`"))).collect::<Result<_, _>>()?,
        None => (0..script.steps.len()).collect(),
    };
    let start = Instant::now();
    let model = raster::Model::new(&scene);
    if flag("--story") {
        for &i in &wanted {
            print!("{}", story::tell(&model, &script, i));
        }
    }
    if let Some(out) = value("--sketch") {
        let fps: f32 = value("--fps").map_or(Ok(2.), |v| v.parse()).map_err(|_| "--fps needs a number")?;
        let (w, h) = value("--size").unwrap_or("320x220".into()).split_once('x').and_then(|(w, h)| Some((w.parse::<usize>().ok()?, h.parse::<usize>().ok()?))).ok_or("--size needs WxH")?;
        let cells: Vec<(usize, f32)> = match value("--times") {
            Some(t) => { let t: Vec<f32> = t.split(',').filter_map(|v| v.parse().ok()).collect(); wanted.iter().flat_map(|&i| t.iter().map(move |&t| (i, t))).collect() }
            None => wanted.iter().flat_map(|&i| { let s = script.steps[i].seconds; (0..=(s * fps) as usize).map(move |k| (i, (k as f32 / fps).min((s - 1e-3).max(0.)))) }).collect(),
        };
        let pictures: Vec<Vec<u8>> = cells.par_iter().map(|&(i, t)| raster::draw(&model, &script.frame(&scene, i, t, None), w, h).rgb()).collect();
        let columns = (1920 / w).clamp(1, cells.len());
        let rows = cells.len().div_ceil(columns);
        let mut all = vec![0u8; columns * w * rows * h * 3];
        for (n, p) in pictures.iter().enumerate() {
            let (x, y) = (n % columns * w, n / columns * h);
            for row in 0..h {
                let at = ((y + row) * columns * w + x) * 3;
                all[at..at + w * 3].copy_from_slice(&p[row * w * 3..(row + 1) * w * 3]);
            }
        }
        let mut e = png::Encoder::new(std::io::BufWriter::new(std::fs::File::create(&out).map_err(|e| e.to_string())?), (columns * w) as u32, (rows * h) as u32);
        e.set_color(png::ColorType::Rgb);
        e.set_depth(png::BitDepth::Eight);
        e.write_header().and_then(|mut w| w.write_image_data(&all)).map_err(|e| e.to_string())?;
        eprintln!("{out}: {} pictures in {:.1} s", cells.len(), start.elapsed().as_secs_f32());
    }
    let mut bad = 0;
    if !flag("--only-sketch") {
        for &i in &wanted {
            let t = Instant::now();
            let flaws = rules::look(&model, &script, i);
            println!("{}: {} flaws ({:.1} s)", script.steps[i].key, flaws.len(), t.elapsed().as_secs_f32());
            for f in &flaws {
                bad += usize::from(f.weight >= 1.);
                println!("  {} {:<10} {:5.1}-{:<5.1} {}", if f.weight >= 1. { "!!" } else { " -" }, f.rule, f.from, f.to, f.text);
            }
        }
        println!("{bad} clear flaws in {} steps, {:.1} s", wanted.len(), start.elapsed().as_secs_f32());
    }
    std::process::exit(i32::from(bad > 0));
}
