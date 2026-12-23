//! The eye workspace without the app: pictures from its real tile shader, and a check of its shapes.
//!
//! `eye shot OUT.png WxH [--view cutaway|front|section] [--near 0..1] [--light 0..1] [--cut 0..1]
//!  [--span MM] [--at R,Z] [--yaw RAD] [--pitch RAD] [--quality N] [--source FILE,FILE]`
//! `eye sheet FILE [--source FILE,FILE]`: one `shot` in each line. The shader is compiled once, which on
//!  a software driver takes far longer than a picture.
//! `eye check`: compares the shapes in WGSL with oculum-optics and looks for overlaps.
//!
//! Needs a Vulkan driver, see the README. `--source` draws another version of the shader files.
use oculum_optics::{FrontEye, front};
use std::{fs, future::Future, pin::pin, task::{Context, Poll, Waker}};
use wgpu::*;
#[path = "../../oculum/src/picking/shader.rs"]
#[allow(dead_code)]
mod shader;

const FILES: &str = "crates/oculum/src/eye/front.wgsl,crates/oculum/src/eye/model.wgsl";

fn wait<T>(f: impl Future<Output = T>) -> T {
    let mut f = pin!(f);
    loop {
        if let Poll::Ready(v) = f.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
            return v;
        }
        std::thread::yield_now();
    }
}

struct Gpu {
    dev: Device,
    queue: Queue,
}

impl Gpu {
    fn new() -> Self {
        let instance = Instance::new(InstanceDescriptor {
            backends: Backends::VULKAN,
            ..InstanceDescriptor::new_without_display_handle()
        });
        let adapter = wait(instance.request_adapter(&Default::default())).expect("a Vulkan adapter");
        let (dev, queue) = wait(adapter.request_device(&Default::default())).expect("a device");
        eprintln!("device: {}", adapter.get_info().name);
        Self { dev, queue }
    }

    fn pipeline(&self, source: &str, entry: &str) -> ComputePipeline {
        let module = self.dev.create_shader_module(ShaderModuleDescriptor { label: None, source: ShaderSource::Wgsl(source.into()) });
        self.dev.create_compute_pipeline(&ComputePipelineDescriptor {
            label: None,
            layout: None,
            module: &module,
            entry_point: Some(entry),
            compilation_options: Default::default(),
            cache: None,
        })
    }

    /// Runs the shader with `input` at binding 0 and returns the `words` of binding 1.
    fn run(&self, pipeline: &ComputePipeline, input: &[f32], words: usize, groups: [u32; 2]) -> Vec<u8> {
        let size = words as u64 * 4;
        let buffer = |size, usage| self.dev.create_buffer(&BufferDescriptor { label: None, size, usage, mapped_at_creation: false });
        let from = buffer(input.len() as u64 * 4, BufferUsages::STORAGE | BufferUsages::COPY_DST);
        let to = buffer(size, BufferUsages::STORAGE | BufferUsages::COPY_SRC);
        let read = buffer(size, BufferUsages::MAP_READ | BufferUsages::COPY_DST);
        self.queue.write_buffer(&from, 0, &input.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>());
        let bind = self.dev.create_bind_group(&BindGroupDescriptor {
            label: None,
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[
                BindGroupEntry { binding: 0, resource: from.as_entire_binding() },
                BindGroupEntry { binding: 1, resource: to.as_entire_binding() },
            ],
        });
        let mut encoder = self.dev.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_compute_pass(&Default::default());
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &bind, &[]);
            pass.dispatch_workgroups(groups[0], groups[1], 1);
        }
        encoder.copy_buffer_to_buffer(&to, 0, &read, 0, size);
        self.queue.submit([encoder.finish()]);
        read.slice(..).map_async(MapMode::Read, |r| r.expect("readback"));
        self.dev.poll(PollType::wait_indefinitely()).expect("the device works");
        read.slice(..).get_mapped_range().expect("mapped").to_vec()
    }
}

/// CPU time of this process in seconds; a software driver works inside it.
fn cpu_seconds() -> f64 {
    let stat = fs::read_to_string("/proc/self/stat").unwrap_or_default();
    let fields: Vec<f64> = stat.rsplit(')').next().unwrap_or("").split_whitespace().filter_map(|v| v.parse().ok()).collect();
    // After the name and the state letter, user and system time are the 11th and 12th number.
    fields.get(10).zip(fields.get(11)).map_or(0.0, |(user, system)| (user + system) / 100.0)
}

fn pupil(light: f32) -> f32 {
    4.0 - 2.75 * light * light * (3.0 - 2.0 * light)
}

fn compile(source: &str) -> (Gpu, ComputePipeline) {
    let source: Vec<String> = source.split(',').map(|f| fs::read_to_string(f).expect(f)).collect();
    let gpu = Gpu::new();
    let start = cpu_seconds();
    let pipeline = gpu.pipeline(&shader::tiles(&source.join("\n"), false), "render_tile");
    println!("pipeline: {:.1} s of CPU time", cpu_seconds() - start);
    (gpu, pipeline)
}

fn source(args: &[String]) -> &str {
    args.iter().position(|a| a == "--source").map_or(FILES, |i| &args[i + 1])
}

fn shot(gpu: &Gpu, pipeline: &ComputePipeline, args: &[String]) {
    let option = |name: &str| args.iter().position(|a| a == name).map(|i| args[i + 1].as_str());
    let number = |name: &str, default: f32| option(name).map_or(default, |v| v.parse().expect(name));
    let [w, h] = <[u32; 2]>::try_from(args[1].split('x').map(|v| v.parse().unwrap()).collect::<Vec<_>>()).expect("WxH");
    let view = option("--view").unwrap_or("cutaway");
    let (yaw, pitch, dist, cut) = match view {
        "front" => (0.35, 0.10, 58.0, 0.0),
        _ => (0.78, 0.22, 50.0, 0.55),
    };
    let mut p = vec![0.0; 68];
    p[0] = w as f32 / h as f32;
    p[2] = number("--yaw", yaw);
    p[3] = number("--pitch", pitch);
    // `span` is the height of the picture in mm.
    let fov = (18.0f32).to_radians().tan();
    p[4] = option("--span").map_or(dist, |v| v.parse::<f32>().unwrap() * 0.5 / fov);
    p[8] = 1.0 / fov;
    let at: Vec<f32> = option("--at").unwrap_or("0,0").split(',').map(|v| v.parse().unwrap()).collect();
    if view == "section" {
        p[4] = number("--span", 34.0) * 0.5;
        p[2] = 0.0;
        p[3] = 0.0;
        p[34] = -at[0] / p[4];
        p[7] = at[1];
        p[9] = 3.0;
    } else {
        p[5] = at[0] * std::f32::consts::FRAC_1_SQRT_2;
        p[6] = p[5];
        p[7] = at[1];
        p[10] = number("--cut", cut);
    }
    p[12] = pupil(number("--light", 0.45));
    p[13] = number("--near", 0.0);
    p[15] = -1.0;
    p[16] = -1.0;
    p[18] = number("--quality", 2.0);
    p[19] = 63.0;
    p[20] = 16383.0;
    p[21] = 16383.0;
    p[29] = 65535.0;
    // An overlay without marks.
    p[36..64].fill(f32::from_bits(0x2000_0000));
    let (mut rgb, mut first) = (Vec::new(), 0.0);
    let mut start = cpu_seconds();
    let rows = 16;
    // The first strip is drawn twice: the driver compiles during the first run.
    for (i, y) in std::iter::once(0).chain((0..h).step_by(rows as usize)).enumerate() {
        let count = rows.min(h - y);
        p[64..68].copy_from_slice(&[w as f32, h as f32, y as f32, count as f32]);
        let data = gpu.run(pipeline, &p, (w * count) as usize, [w.div_ceil(8), count.div_ceil(8)]);
        if i == 0 {
            first = cpu_seconds() - start;
            start = cpu_seconds();
            continue;
        }
        rgb.extend(data.as_chunks::<4>().0.iter().flat_map(|c| [c[0], c[1], c[2]]));
    }
    println!("{}: first strip {first:.1} s, picture {:.2} s of CPU time", args[0], cpu_seconds() - start);
    let mut encoder = png::Encoder::new(fs::File::create(&args[0]).expect("the output file"), w, h);
    encoder.set_color(png::ColorType::Rgb);
    encoder.write_header().unwrap().write_image_data(&rgb).unwrap();
}

/// Points of a meridian through a process (turn 0) and through a valley.
fn check() {
    const PROBE: &str = r#"
@group(0) @binding(0) var<storage, read> params: array<f32>;
@group(0) @binding(1) var<storage, read_write> out: array<vec4f>;
fn u(i: u32) -> f32 { return params[i]; }
@compute @workgroup_size(64)
fn probe(@builtin(global_invocation_id) id: vec3u) {
    if (id.x * 2u >= arrayLength(&out)) { return; }
    oc_front_setup();
    let m = vec2f(params[16u + 2u * id.x], params[17u + 2u * id.x]);
    let turn = params[14];
    let p = vec3f(m.x * cos(turn), m.x * sin(turn), m.y);
    let cornea = oc_cornea_sd(p);
    out[2u * id.x] = vec4f(oc_lens_sd(m), oc_iris_sd(m, params[12]), oc_ciliary_sd(m, turn), oc_zonule_sd(m, turn));
    out[2u * id.x + 1u] = vec4f(cornea, oc_angle_sd(m), oc_ciliary_base(m));
}"#;
    let source = fs::read_to_string("crates/oculum/src/eye/front.wgsl").expect("run it in the root of the repository");
    let gpu = Gpu::new();
    let pipeline = gpu.pipeline(&format!("{source}\n{PROBE}"), "probe");
    const STEP: f64 = 0.02;
    let points: Vec<[f64; 2]> = (0..600).flat_map(|i| (0..500).map(move |k| [f64::from(i) * STEP + 0.01, 4.0 + f64::from(k) * STEP])).collect();
    let mut failed = false;
    for near in [0.0, 0.03, 0.25, 0.5, 1.0] {
        for light in [0.0, 0.45, 1.0] {
            for turn in [0.0, std::f32::consts::PI / front::PROCESSES as f32] {
                let rp = pupil(light);
                let eye = FrontEye::of_view(f64::from(near), f64::from(rp));
                let mut input = vec![0.0; 16];
                input[12] = rp;
                input[13] = near;
                input[14] = turn;
                input.extend(points.iter().flatten().map(|&v| v as f32));
                let data = gpu.run(&pipeline, &input, points.len() * 8, [(points.len() as u32).div_ceil(64), 1]);
                let mut wrong = [0; 3];
                let mut overlap = [0; 6];
                let mut lens_volume = 0.0;
                for (&[r, z], d) in points.iter().zip(data.as_chunks::<32>().0) {
                    let d: Vec<f64> = d.as_chunks::<4>().0.iter().map(|b| f64::from(f32::from_le_bytes(*b))).collect();
                    let [lens, iris, ciliary, zonule, cornea, cornea_back, wall] = [0, 1, 2, 3, 4, 5, 6].map(|i| d[i]);
                    let in_lens = r < eye.lens.equator_radius && z < eye.lens.surface_z(r, true) && z > eye.lens.surface_z(r, false);
                    let in_iris = r > eye.iris.pupil_radius && r < front::IRIS_ROOT[0] && z > eye.iris.back_z(r) && z < eye.iris.front_z(r);
                    // A point within 0.004 mm of a surface may fall on either side.
                    wrong[0] += usize::from((lens < 0.0) != in_lens && lens.abs() > 0.004);
                    if (iris < 0.0) != in_iris && iris.abs() > 0.004 {
                        wrong[1] += 1;
                        println!("  iris: {iris:.4} at r {r:.3}, z {z:.3}; in Rust from {:.4} to {:.4}", eye.iris.back_z(r), eye.iris.front_z(r));
                    }
                    let in_cornea = r < 5.4 && z < eye.cornea_z(r, true) && z > eye.cornea_z(r, false);
                    wrong[2] += usize::from(r < 5.4 && (cornea < 0.0 && cornea_back > 0.0) != in_cornea && cornea.abs().min(cornea_back.abs()) > 0.004);
                    let deep = |a: f64, b: f64| usize::from(a < -0.004 && b < -0.004);
                    overlap[0] += deep(lens, iris);
                    overlap[1] += deep(lens, ciliary);
                    overlap[2] += deep(iris, zonule);
                    // The iris grows out of the ciliary body and the wall only at its root.
                    overlap[3] += if r < 5.5 { deep(iris, ciliary.min(wall)) } else { 0 };
                    overlap[4] += if r < 5.4 { deep(iris, -cornea_back) } else { 0 };
                    // The bundles end on the lens and may sink into it by their own radius.
                    overlap[5] += usize::from(lens < -0.07 && zonule < 0.0);
                    if lens < 0.0 {
                        lens_volume += std::f64::consts::TAU * r * STEP * STEP;
                    }
                }
                let bad = wrong.iter().chain(&overlap).any(|&n| n > 0) || (lens_volume / eye.lens.volume() - 1.0).abs() > 0.01;
                failed |= bad;
                println!(
                    "near {near:4} pupil {:.1} mm turn {turn:.3}: lens {lens_volume:.1} mm³, points on another side than in Rust (lens, iris, cornea) {wrong:?}, overlaps {overlap:?}{}",
                    2.0 * rp,
                    if bad { "  FAILED" } else { "" }
                );
            }
        }
    }
    std::process::exit(i32::from(failed));
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("shot") if args.len() > 2 => {
            let (gpu, pipeline) = compile(source(&args));
            shot(&gpu, &pipeline, &args[1..]);
        }
        Some("sheet") if args.len() > 1 => {
            let (gpu, pipeline) = compile(source(&args));
            for line in fs::read_to_string(&args[1]).expect("the list").lines() {
                let args: Vec<String> = line.split_whitespace().map(str::to_owned).collect();
                shot(&gpu, &pipeline, &args);
            }
        }
        Some("check") => check(),
        _ => eprintln!("eye shot OUT.png WxH [options] | eye sheet FILE | eye check"),
    }
}
