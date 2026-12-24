//! Renders scenes to PNG. See the README.
#[cfg(not(target_arch = "wasm32"))]
mod coarse;
#[cfg(not(target_arch = "wasm32"))]
mod draw;
#[cfg(not(target_arch = "wasm32"))]
mod edges;
#[cfg(not(target_arch = "wasm32"))]
mod film;
#[cfg(not(target_arch = "wasm32"))]
mod kept;
#[cfg(not(target_arch = "wasm32"))]
mod reuse;
#[cfg(not(target_arch = "wasm32"))]
mod scenes;
#[cfg(not(target_arch = "wasm32"))]
mod shape;

#[cfg(target_arch = "wasm32")]
fn main() {}

#[cfg(not(target_arch = "wasm32"))]
fn main() {
    if let Err(e) = native::run() {
        eprintln!("{e}\n\n{}", native::USAGE);
        std::process::exit(1);
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use crate::{coarse, draw, film, kept, reuse, scenes};
    use oculum_scene::gpu::{Quality, Slice, View};
    use oculum_scene::{Scene, Script};
    use std::collections::HashMap;

    pub const USAGE: &str = "\
oculum-preview shot  SCENE.osc SCRIPT.json STEP TIME WxH OUT.png [options]
oculum-preview sheet SCENE.osc SCRIPT.json WxH OUT.png [options]     every step, WxH each
oculum-preview test  NAME STEP TIME WxH OUT.png [options]            built-in: materials tissue bone bend heart-parts fluid dissolve
oculum-preview materials OUT.png [options]
oculum-preview film  SCENE.osc SCRIPT.json OUTDIR [options]          pictures for devices without a GPU
oculum-preview cost [--phone | --light]                             cost of every material per pixel
oculum-preview passes SCENE.osc SCRIPT.json STEP TIME WxH [--triangles SHARE] [--only 'TEXT;TEXT'] [--runs 4]   what each pass and each kind of detail costs
oculum-preview reuse SCENE.osc SCRIPT.json WxH [--tile 64]          how much of the picture is new from moment to moment
oculum-preview kept SCENE.osc SCRIPT.json STEP WxH [--looks 21] [--out NAME]   draws only new tiles, and compares with full pictures
oculum-preview pieces SCENE.osc SCRIPT.json STEP TIME WxH           triangles that a picture draws when it is cut into tiles
oculum-preview shaders DIR                                           every shader module as text
options: --yaw DEG --pitch DEG --zoom LOG --pan-x F --pan-y F --label KEY --exposure STOPS --samples N --phone --light --film --msaa 1|4 --presets --slices --ids --times --warp DEG";

    struct Args {
        plain: Vec<String>,
        named: HashMap<String, String>,
    }
    impl Args {
        fn parse() -> Args {
            let (mut plain, mut named) = (vec![], HashMap::new());
            let mut args = std::env::args().skip(1).peekable();
            while let Some(a) = args.next() {
                match a.strip_prefix("--") {
                    Some(flag @ ("phone" | "light" | "slices" | "ids" | "times" | "film" | "presets")) => {
                        named.insert(flag.to_string(), String::new());
                    }
                    Some(key) => {
                        named.insert(key.to_string(), args.next().unwrap_or_default());
                    }
                    None => plain.push(a),
                }
            }
            Args { plain, named }
        }
        fn at(&self, i: usize) -> Result<&str, String> {
            self.plain.get(i).map(String::as_str).ok_or("missing argument".to_string())
        }
        fn number(&self, key: &str, default: f32) -> Result<f32, String> {
            self.named.get(key).map_or(Ok(default), |v| v.parse().map_err(|_| format!("--{key} needs a number")))
        }
    }
    fn size(text: &str) -> Result<(u32, u32), String> {
        let (w, h) = text.split_once('x').ok_or("size must be WxH")?;
        Ok((w.parse().map_err(|_| "bad width")?, h.parse().map_err(|_| "bad height")?))
    }
    /// With `presets`, materials that have the key of a preset take its current values.
    fn load(scene: &str, script: &str, presets: bool) -> Result<(Scene, Script), String> {
        let bytes = std::fs::read(scene).map_err(|e| format!("{scene}: {e}"))?;
        let text = std::fs::read_to_string(script).map_err(|e| format!("{script}: {e}"))?;
        let (mut scene, script) = (Scene::read(&bytes)?, Script::parse(&text)?);
        if presets {
            for m in &mut scene.materials {
                if let Some(new) = oculum_scene::presets::material(&m.key) {
                    *m = new;
                }
            }
        }
        for p in script.problems(&scene) {
            eprintln!("warning: {p}");
        }
        Ok((scene, script))
    }
    fn view(args: &Args, script: &Script, step: usize, time: f32) -> Result<View, String> {
        let s = &script.steps[step];
        let camera = s.camera_at(script.local_time(step, time)).orbit(
            args.number("yaw", 0.)?.to_radians(),
            args.number("pitch", 0.)?.to_radians(),
            args.number("zoom", 0.)?,
            [args.number("pan-x", 0.)?, args.number("pan-y", 0.)?],
        );
        let highlight = match args.named.get("label") {
            Some(key) => {
                s.labels.iter().position(|l| l.key == *key).ok_or(format!("step has no label `{key}`"))? as u32 + 1
            }
            None => 0,
        };
        let mut quality = match (args.named.contains_key("phone"), args.named.contains_key("light")) {
            (_, true) => Quality::LIGHT,
            (true, _) => Quality::PHONE,
            _ if args.named.contains_key("film") || args.plain[0] == "film" => Quality::FILM,
            _ => Quality::DESKTOP,
        };
        if args.named.contains_key("msaa") {
            quality.samples = if args.number("msaa", 4.)? > 1. { 4 } else { 1 };
        }
        Ok(View {
            camera,
            highlight,
            exposure: args.number("exposure", 0.)?,
            quality,
            slice: args.named.contains_key("slices").then_some(Slice { triangles: 60_000, pixels: 160_000 }),
            ids: args.named.contains_key("ids"),
            ..Default::default()
        })
    }
    fn step(script: &Script, name: &str) -> Result<usize, String> {
        script
            .step(name)
            .or_else(|| name.parse().ok().filter(|&i: &usize| i < script.steps.len()))
            .ok_or(format!("no step `{name}`"))
    }

    pub fn run() -> Result<(), String> {
        let args = Args::parse();
        let samples = args.number("samples", 1.)? as u32;
        let single = |scene: &Scene, script: &Script, name: &str, time: &str, wh: &str, out: &str| {
            let i = step(script, name)?;
            if time.contains(',') {
                // Moments next to each other show how something moves.
                let times = time.split(',').map(|t| t.parse().map_err(|_| "bad time"));
                let cells = times.map(|t| t.map(|t| (i, t))).collect::<Result<Vec<_>, _>>()?;
                return sheet(&args, scene, script, &cells, size(wh)?, out, samples);
            }
            let time: f32 = if time == "still" { script.steps[i].still } else { time.parse().map_err(|_| "bad time")? };
            let (width, height) = size(wh)?;
            let view = view(&args, script, i, time)?;
            let studio = draw::Studio::new();
            let gpu = studio.upload(scene, &view);
            let canvas = studio.canvas(width, height);
            let ids = studio.draw(&gpu, &script.frame(scene, i, time, None), &view, &canvas, samples);
            let turn = args.number("warp", 0.)?.to_radians();
            let pixels = match turn {
                0. => studio.read(canvas.color()),
                _ => studio.warp(&canvas, &view.camera.orbit(turn, turn * 0.5, 0., [0.; 2])),
            };
            eprintln!("{} triangles", scene.indices.len() / 3);
            draw::save(out, width, height, &pixels);
            if args.named.contains_key("times") {
                for (piece, ms) in studio.times.borrow().iter() {
                    println!("{ms:9.1} ms  {:<15}{:>9} px {:>8} tri", piece.pass, piece.pixels, piece.triangles);
                }
            }
            for spot in ids.map(|m| m.spots(&[])).unwrap_or_default() {
                println!("{}: {spot:?}", script.steps[i].labels[spot.label as usize - 1].key);
            }
            Ok(())
        };
        match args.at(0)? {
            "shot" => {
                let (scene, script) = load(args.at(1)?, args.at(2)?, args.named.contains_key("presets"))?;
                single(&scene, &script, args.at(3)?, args.at(4)?, args.at(5)?, args.at(6)?)
            }
            "cost" => {
                let (w, h) = size(args.named.get("size").map_or("320x240", String::as_str))?;
                let studio = draw::Studio::new();
                let canvas = studio.canvas(w, h);
                let load = |key: &str| -> Result<_, String> {
                    let material = oculum_scene::presets::material(key).ok_or(format!("no preset `{key}`"))?;
                    let (scene, script) = scenes::sheet(material);
                    let view = view(&args, &script, 0, 0.)?;
                    let gpu = studio.upload(&scene, &view);
                    let frame = script.frame(&scene, 0, 0., None);
                    Ok((gpu, frame, view))
                };
                let plain = load("instrument-black")?;
                println!("main pass at {w}x{h}, relative to plain plastic");
                for m in oculum_scene::presets::all() {
                    let one = load(&m.key)?;
                    // In turns, so other programs slow both alike; the fastest run is the least
                    // disturbed one.
                    let mut best = [f32::MAX; 2];
                    for _ in 0..7 {
                        for ((gpu, frame, view), best) in [&plain, &one].into_iter().zip(&mut best) {
                            studio.draw(gpu, frame, view, &canvas, 1);
                            let main = studio.times.borrow().iter().filter(|t| t.0.pass == "main").map(|t| t.1).sum();
                            *best = best.min(main);
                        }
                    }
                    println!("{:5.2}  {}", best[1] / best[0], m.key);
                }
                Ok(())
            }
            "pieces" => {
                let (scene, script) = load(args.at(1)?, args.at(2)?, false)?;
                let i = step(&script, args.at(3)?)?;
                let time = if args.at(4)? == "still" { script.steps[i].still } else { args.at(4)?.parse().map_err(|_| "bad time")? };
                let (w, h) = size(args.at(5)?)?;
                let (studio, view) = (draw::Studio::new(), view(&args, &script, i, time)?);
                let (gpu, canvas, frame) = (studio.upload(&scene, &view), studio.canvas(w, h), script.frame(&scene, i, time, None));
                for pixels in [4_096, 16_384, 65_536, 262_144, 1_048_576, 100_000_000] {
                    let view = View { slice: Some(Slice { triangles: 200_000, pixels }), ..view.clone() };
                    let job = loop {
                        match studio.renderer.begin(&studio.dev, &gpu, &frame, &view, &canvas) {
                            Some(job) => break job,
                            None => studio.renderer.poll(&studio.dev, &studio.queue),
                        }
                    };
                    let of = |pass: &str| job.pieces().filter(|p| p.pass == pass).fold((0, 0u64), |s, p| (s.0 + 1, s.1 + u64::from(p.triangles)));
                    let (count, main) = of("main");
                    let others: u64 = job.pieces().filter(|p| p.pass != "main").map(|p| u64::from(p.triangles)).sum();
                    println!("tiles of {pixels:>9} pixels: {count:>5} tiles, {:>8.1} million triangles in the main pass, {:.1} in all others", main as f64 / 1e6, others as f64 / 1e6);
                }
                Ok(())
            }
            // The first pictures on an unknown device, cut and sent by the rules of the worker.
            "first" => {
                use oculum_stage::tiles::{Load, Pieces, step_ms};
                let (scene, script) = load(args.at(1)?, args.at(2)?, false)?;
                let i = step(&script, args.at(3)?)?;
                let budget = step_ms(args.named.contains_key("software"));
                let studio = draw::Studio::new();
                let base = view(&args, &script, i, 0.)?;
                let (gpu, frame) = (studio.upload(&scene, &base), script.frame(&scene, i, 0., None));
                let mut pieces = Pieces::default();
                println!("{} triangles, {budget} ms for a submission", scene.indices.len() / 3);
                for text in args.at(4)?.split(',') {
                    let (w, h) = size(text)?;
                    let [triangles, pixels] = pieces.limits(budget, w * h);
                    let view = View { slice: Some(Slice { triangles, pixels }), ..base.clone() };
                    let (canvas, begun) = (studio.canvas(w, h), std::time::Instant::now());
                    let mut job = loop {
                        match studio.renderer.begin(&studio.dev, &gpu, &frame, &view, &canvas) {
                            Some(job) => break job,
                            None => studio.renderer.poll(&studio.dev, &studio.queue),
                        }
                    };
                    let (made, all) = (begun.elapsed().as_secs_f32(), job.pieces().count());
                    let (start, mut sent, mut longest) = (std::time::Instant::now(), 0, 0f32);
                    let mut by: Vec<(&str, u32, f32)> = vec![];
                    while !job.progress().finished() && start.elapsed().as_secs() < 240 {
                        let mut loads: Vec<Load> = job.pieces().map(|p| Load { pass: p.pass, triangles: p.triangles, pixels: p.pixels * p.samples.max(1) }).take(64).collect();
                        loads.truncate(pieces.batch(loads.iter().copied(), budget));
                        let at = std::time::Instant::now();
                        for _ in &loads {
                            job.step(&studio.dev, &studio.queue);
                        }
                        studio.dev.poll(wgpu::PollType::wait_indefinitely()).map_err(|e| e.to_string())?;
                        let ms = at.elapsed().as_secs_f32() * 1e3;
                        pieces.observe(&loads, ms);
                        (sent, longest) = (sent + 1, longest.max(ms));
                        for l in &loads {
                            let k = by.iter().position(|b| b.0 == l.pass).unwrap_or_else(|| { by.push((l.pass, 0, 0.)); by.len() - 1 });
                            (by[k].1, by[k].2) = (by[k].1 + 1, by[k].2 + ms / loads.len() as f32);
                        }
                    }
                    let done = job.progress();
                    println!("{w}x{h}: cut at {triangles} triangles and {pixels} pixels, {all} pieces, {sent} submissions, {}/{} done in {:.1} s (shaders before that {made:.1} s), longest {longest:.0} ms", done.done, done.total, start.elapsed().as_secs_f32());
                    println!("    {}", by.iter().map(|b| format!("{} {} pieces {:.1} s", b.0, b.1, b.2 / 1e3)).collect::<Vec<_>>().join(", "));
                }
                Ok(())
            }
            // The edges of the atlas, which has a renderer of its own.
            "edges" => crate::edges::run(),
            "passes" => {
                let (mut scene, script) = load(args.at(1)?, args.at(2)?, false)?;
                let share = args.number("triangles", 1.)?;
                if share < 1. {
                    coarse::reduce(&mut scene, share);
                }
                let only = args.named.get("only").map_or("", String::as_str);
                let i = step(&script, args.at(3)?)?;
                let time = if args.at(4)? == "still" { script.steps[i].still } else { args.at(4)?.parse().map_err(|_| "bad time")? };
                passes(&scene, &script.frame(&scene, i, time, None), &view(&args, &script, i, time)?, size(args.at(5)?)?, only, args.number("runs", 4.)? as u32);
                Ok(())
            }
            "kept" => {
                let (scene, script) = load(args.at(1)?, args.at(2)?, false)?;
                let (i, (w, h)) = (step(&script, args.at(3)?)?, size(args.at(4)?)?);
                let same = kept::run(&scene, &script, i, &view(&args, &script, i, 0.)?, [w, h], args.number("looks", 21.)? as u32, args.named.get("out").map(String::as_str));
                if same { Ok(()) } else { Err("the pictures differ".into()) }
            }
            "reuse" => {
                let (scene, script) = load(args.at(1)?, args.at(2)?, false)?;
                reuse::run(&scene, &script, size(args.at(3)?)?, args.number("tile", 64.)?.max(8.) as usize);
                Ok(())
            }
            "shaders" => {
                let dir = args.at(1)?;
                std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
                for (name, text) in oculum_scene::gpu::shaders::all() {
                    let path = format!("{dir}/{}.wgsl", name.replace(' ', "-"));
                    std::fs::write(&path, text).map_err(|e| format!("{path}: {e}"))?;
                }
                Ok(())
            }
            "materials" => {
                let (scene, script) = scenes::materials();
                single(&scene, &script, "all", "0", "1960x1680", args.at(1)?)
            }
            "test" => {
                let (scene, script) = match args.at(1)? {
                    "materials" => scenes::materials(),
                    "tissue" => scenes::tissue(),
                    "bone" => scenes::bone(),
                    "bend" => scenes::bend(),
                    "heart-parts" => scenes::heart_parts(),
                    "fluid" => scenes::fluid(),
                    "dissolve" => scenes::dissolve(),
                    other => return Err(format!("no test scene `{other}`")),
                };
                single(&scene, &script, args.at(2)?, args.at(3)?, args.at(4)?, args.at(5)?)
            }
            "film" => {
                let (scene, script) = load(args.at(1)?, args.at(2)?, args.named.contains_key("presets"))?;
                let (width, height) = size(args.named.get("size").map_or("960x720", String::as_str))?;
                let options = film::Options {
                    steps: args.named.get("steps").map_or(vec![], |s| s.split(',').map(str::to_string).collect()),
                    size: [width, height],
                    fps: args.number("fps", 12.)?,
                    samples: [args.number("samples", 2.)? as u32, args.number("orbit-samples", 3.)? as u32],
                    quality: args.number("quality", 65.)?,
                    limit: args.named.contains_key("limit").then_some(args.number("limit", 0.)? as usize),
                    lock: args.named.get("lock").map(Into::into),
                    threads: args.number("threads", 2.)?.max(1.) as usize,
                    few: args.named.contains_key("few"),
                };
                film::run(&scene, &script, args.at(3)?.as_ref(), &|i, t| view(&args, &script, i, t), &options)
            }
            "sheet" => {
                let (scene, script) = load(args.at(1)?, args.at(2)?, args.named.contains_key("presets"))?;
                let cells: Vec<(usize, f32)> = script.steps.iter().enumerate().map(|(i, s)| (i, s.still)).collect();
                sheet(&args, &scene, &script, &cells, size(args.at(3)?)?, args.at(4)?, samples)
            }
            other => Err(format!("unknown command `{other}`")),
        }
    }
    /// The same picture with one thing changed at a time: ms of each pass, the least of some runs.
    fn passes(scene: &Scene, frame: &oculum_scene::Frame, view: &View, (w, h): (u32, u32), only: &str, runs: u32) {
        let high = Quality::DESKTOP;
        let counts = |f: &dyn Fn(&mut oculum_scene::gpu::Counts)| {
            let mut q = high;
            f(&mut q.counts);
            q
        };
        let small = |v: u32| (v as f32 * 0.5f32.sqrt()).round() as u32;
        let ways: Vec<(&str, Quality, bool, [u32; 2])> = vec![
            ("high", high, false, [w, h]),
            ("high, half the pixels", high, false, [small(w), small(h)]),
            ("high, few shadow reads", high, true, [w, h]),
            ("high, one shadow read", counts(&|c| (c.shadow, c.blockers) = (1, 1)), false, [w, h]),
            ("high, no pattern", counts(&|c| c.pattern = false), false, [w, h]),
            ("high, no diffusion", counts(&|c| c.scatter = false), false, [w, h]),
            ("high, 1 sample", Quality { samples: 1, ..high }, false, [w, h]),
            ("medium", Quality { shadow: 2048, ..Quality::PHONE }, false, [w, h]),
            ("light", Quality { scale: 1., ..Quality::LIGHT }, false, [w, h]),
        ];
        const PASSES: [&str; 9] = ["shadow", "normals", "occlusion", "occlusion blur", "depth", "main", "diffusion", "bloom", "finish"];
        let studio = draw::Studio::new();
        // Another picture in between, so that the shadow map is drawn again.
        let mut other = frame.clone();
        if let Some(j) = other.joints.last_mut() {
            *j = oculum_scene::Rigid::about(oculum_scene::V3::ZERO, oculum_scene::Quat::ID, oculum_scene::math::v3(0.01, 0., 0.)).into();
        }
        println!("{w}x{h}, {} triangles, ms of CPU on a software driver", scene.indices.len() / 3);
        println!("{:<24}{:>9}{}", "", "all", PASSES.map(|p| format!("{p:>15}")).concat());
        for (name, quality, brief, [w, h]) in ways.into_iter().filter(|w| only.is_empty() || only.split(';').any(|o| o == w.0)) {
            let view = View { quality, brief, slice: Some(Slice { triangles: 20_000_000, pixels: 100_000_000 }), ..view.clone() };
            let gpu = studio.upload(scene, &view);
            let canvas = studio.canvas(w, h);
            let mut best = [f32::MAX; PASSES.len()];
            for run in 0..runs {
                studio.draw(&gpu, if run % 2 == 0 { frame } else { &other }, &view, &canvas, 1);
                for (pass, best) in PASSES.iter().zip(&mut best) {
                    *best = best.min(studio.cpu.borrow().iter().filter(|t| t.0.pass == *pass).map(|t| t.1).sum());
                }
            }
            println!("{name:<24}{:>9.0}{}", best.iter().sum::<f32>(), best.map(|b| format!("{b:>15.0}")).concat());
        }
    }
    /// One picture for each step and time.
    fn sheet(
        args: &Args,
        scene: &Scene,
        script: &Script,
        cells: &[(usize, f32)],
        (w, h): (u32, u32),
        out: &str,
        samples: u32,
    ) -> Result<(), String> {
        let count = cells.len() as u32;
        let columns = (count as f32).sqrt().ceil() as u32;
        let rows = count.div_ceil(columns);
        let mut all = vec![0u8; (w * columns * h * rows * 4) as usize];
        let studio = draw::Studio::new();
        let gpu = studio.upload(scene, &view(args, script, 0, 0.)?);
        let canvas = studio.canvas(w, h);
        for (i, &(step, time)) in cells.iter().enumerate() {
            let view = view(args, script, step, time)?;
            studio.draw(&gpu, &script.frame(scene, step, time, None), &view, &canvas, samples);
            let pixels = studio.read(canvas.color());
            let (x, y) = (i as u32 % columns * w, i as u32 / columns * h);
            for (row, line) in pixels.chunks_exact(w as usize * 4).enumerate() {
                let at = (((y + row as u32) * w * columns + x) * 4) as usize;
                all[at..at + line.len()].copy_from_slice(line);
            }
        }
        draw::save(out, w * columns, h * rows, &all);
        Ok(())
    }
}
