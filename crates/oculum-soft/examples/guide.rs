//! Draws one moment of a guide without a browser, to look at and to time.
//!     guide OUT.png PACK SCRIPT STEP SECONDS WIDTH HEIGHT [yaw] [samples]
use oculum_scene::{Scene, Script, Vertex};
use oculum_soft::guide::{Engine, Times, picture};
use std::io::Read;

/// Computing time of this thread in ms.
fn cpu() -> f64 {
    std::fs::read_to_string("/proc/thread-self/schedstat")
        .unwrap()
        .split(' ')
        .next()
        .unwrap()
        .parse::<f64>()
        .unwrap()
        / 1e6
}

fn save(path: &str, [w, h]: [usize; 2], rgba: &[u8]) {
    let mut png = png::Encoder::new(std::fs::File::create(path).unwrap(), w as u32, h as u32);
    png.set_color(png::ColorType::Rgba);
    png.set_depth(png::BitDepth::Eight);
    png.write_header().unwrap().write_image_data(rgba).unwrap();
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let num = |i: usize, or: f32| a.get(i).and_then(|v| v.parse().ok()).unwrap_or(or);
    let mut raw = vec![];
    flate2::read::GzDecoder::new(&std::fs::read(&a[1]).unwrap()[..])
        .read_to_end(&mut raw)
        .unwrap();
    let began = cpu();
    let scene = Scene::read(&raw).unwrap();
    let rest: Vec<Vertex> = scene
        .parts
        .iter()
        .flat_map(|p| (0..p.vertices).map(|i| scene.vertex(p, i)))
        .collect();
    let read = cpu() - began;
    let script = Script::parse(&std::fs::read_to_string(&a[2]).unwrap()).unwrap();
    let began = cpu();
    let engine = Engine::new();
    println!(
        "{} {}: scene {read:.0} ms, noise and studio {:.0} ms (once)",
        a[3],
        a[4],
        cpu() - began
    );
    let step = script.step(&a[3]).unwrap();
    let (t, size) = (num(4, 0.), [num(5, 960.) as usize, num(6, 680.) as usize]);
    let frame = script.frame(&scene, step, t, None);
    let camera = frame.camera.orbit(num(7, 0.), 0., 0., [0.; 2]);
    let samples = num(8, 4.) as u32;
    let (mut sum, mut moved, mut all) = (vec![], None, 0.);
    for s in 1..=samples {
        let shift = [[0., 0.], [0.25, -0.375], [-0.375, 0.125], [0.125, 0.375]][(s as usize - 1) % 4];
        let mut times = Times::new(&cpu);
        let (rgba, m) = picture(
            &engine,
            &scene,
            &rest,
            &frame,
            &camera,
            size,
            shift,
            moved.as_deref(),
            &mut times,
        );
        moved = Some(m);
        all += times.total();
        println!(
            "  sample {s}: {:.0} ms: {}",
            times.total(),
            times
                .laps
                .iter()
                .map(|(n, v)| format!("{n} {v:.0}"))
                .collect::<Vec<_>>()
                .join(", ")
        );
        oculum_soft::blend(&mut sum, &rgba, s);
    }
    println!("  all samples: {all:.0} ms");
    // A small one, as while turning (pose kept) and while playing (new pose).
    let small = size.map(|v| v * 2 / 5);
    let mut turn = Times::new(&cpu);
    picture(
        &engine,
        &scene,
        &rest,
        &frame,
        &frame.camera.orbit(0.1, 0., 0., [0.; 2]),
        small,
        [0.; 2],
        moved.as_deref(),
        &mut turn,
    );
    let mut play = Times::new(&cpu);
    let (rgba, _) = picture(
        &engine,
        &scene,
        &rest,
        &script.frame(&scene, step, t + 0.1, None),
        &frame.camera,
        small,
        [0.; 2],
        None,
        &mut play,
    );
    let list = |t: &Times| {
        t.laps
            .iter()
            .map(|(n, v)| format!("{n} {v:.0}"))
            .collect::<Vec<_>>()
            .join(", ")
    };
    println!(
        "  small {}x{}: turning {:.0} ms ({}), playing {:.0} ms ({})",
        small[0],
        small[1],
        turn.total(),
        list(&turn),
        play.total(),
        list(&play)
    );
    save(&a[0], size, &sum);
    save(&a[0].replace(".png", "-small.png"), small, &rgba);
}
