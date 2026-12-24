//! Runs the renderer on a native device.
use oculum_scene::gpu::{Canvas, IdMap, Piece, Renderer, SceneGpu, View};
use oculum_scene::{Camera, Frame, Scene};
use std::future::Future;
use std::pin::pin;
use std::task::{Context, Poll, Waker};
use wgpu::*;

/// Native wgpu futures resolve while they are polled.
fn wait<T>(f: impl Future<Output = T>) -> T {
    let mut f = pin!(f);
    loop {
        if let Poll::Ready(v) = f.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
            return v;
        }
        std::thread::yield_now();
    }
}

/// ms of CPU that this program has used on all its threads. A software driver does its work there, so
/// this says what a piece costs even while other programs use the machine.
fn used() -> f32 {
    // Nanoseconds at work, for each thread.
    let one = |t: std::io::Result<std::fs::DirEntry>| {
        let text = std::fs::read_to_string(t.ok()?.path().join("schedstat")).ok()?;
        text.split(' ').next()?.parse::<f64>().ok()
    };
    std::fs::read_dir("/proc/self/task").map_or(0., |all| all.filter_map(one).sum::<f64>() / 1e6) as f32
}

pub struct Studio {
    pub dev: Device,
    pub queue: Queue,
    pub renderer: Renderer,
    /// Pieces of the last picture and their GPU time in ms.
    pub times: std::cell::RefCell<Vec<(Piece, f32)>>,
    /// The same in CPU time, for pictures drawn in steps on a software driver.
    pub cpu: std::cell::RefCell<Vec<(Piece, f32)>>,
    /// Time the last picture took, without start-up.
    pub seconds: std::cell::Cell<f32>,
    /// Number of the last job.
    pub number: std::cell::Cell<u64>,
}
impl Studio {
    pub fn new() -> Studio {
        let instance = Instance::new(InstanceDescriptor {
            backends: Backends::VULKAN,
            ..InstanceDescriptor::new_without_display_handle()
        });
        let adapter = wait(instance.request_adapter(&Default::default())).expect("a Vulkan adapter (see the README)");
        // Default WebGPU limits, like the browser.
        // The clock is optional: the renderer only measures passes when it is there.
        let desc = DeviceDescriptor {
            required_features: adapter.features() & Features::TIMESTAMP_QUERY,
            ..Default::default()
        };
        let (dev, queue) = wait(adapter.request_device(&desc)).expect("a device");
        eprintln!("device: {}", adapter.get_info().name);
        let renderer = Renderer::new(&dev, &queue);
        Studio { dev, queue, renderer, times: Default::default(), cpu: Default::default(), seconds: Default::default(), number: Default::default() }
    }
    pub fn upload(&self, scene: &Scene, view: &View) -> SceneGpu {
        let mut gpu = self.renderer.upload(&self.dev, &self.queue, scene, &view.quality);
        while gpu.feed(&self.queue, scene, 4 << 20) < 1. {}
        gpu
    }
    pub fn canvas(&self, width: u32, height: u32) -> Canvas {
        Canvas::new(&self.dev, width, height)
    }
    fn settle(&self) {
        self.dev.poll(PollType::wait_indefinitely()).expect("the device works");
    }
    /// Draws one picture into `canvas`, or adds `samples` to its average when more than one.
    pub fn draw(&self, scene: &SceneGpu, frame: &Frame, view: &View, canvas: &Canvas, samples: u32) -> Option<IdMap> {
        let view = View { refine: samples > 1, ..view.clone() };
        let (start, mut compile) = (std::time::Instant::now(), std::time::Duration::ZERO);
        let mut ids = None;
        for _ in 0..samples.max(1) {
            let waiting = std::time::Instant::now();
            let mut job = loop {
                if let Some(job) = self.renderer.begin(&self.dev, scene, frame, &view, canvas) {
                    break job;
                }
                if let Some(error) = self.renderer.error() {
                    panic!("{error}");
                }
                self.renderer.poll(&self.dev, &self.queue);
            };
            compile += waiting.elapsed();
            let names: Vec<_> = job.pieces().collect();
            self.number.set(job.number());
            let mut costs = vec![];
            for piece in &names {
                let before = used();
                let finished = job.step(&self.dev, &self.queue).finished();
                self.settle();
                costs.push((*piece, used() - before));
                if finished {
                    break;
                }
            }
            *self.cpu.borrow_mut() = costs;
            if let Some(Ok(times)) = job.take_times().and_then(|read| read.get()) {
                *self.times.borrow_mut() = names.into_iter().zip(times).map(|(p, (_, ms))| (p, ms)).collect();
            }
            ids = job.take_ids().map(|read| loop {
                self.settle();
                if let Some(map) = read.get() {
                    break map.expect("ids come back");
                }
            });
        }
        self.seconds.set((start.elapsed() - compile).as_secs_f32());
        if compile.as_secs_f32() > 0.5 {
            eprintln!("start-up {:.1} s, drawing {:.1} s", compile.as_secs_f32(), self.seconds.get());
        }
        ids
    }
    /// The canvas as seen from another camera.
    pub fn warp(&self, canvas: &Canvas, camera: &Camera) -> Vec<u8> {
        let [width, height] = canvas.size();
        let to = Canvas::new(&self.dev, width, height);
        let view = to.color().create_view(&Default::default());
        while self.renderer.warp(&self.dev, &self.queue, canvas, camera, &view, TextureFormat::Rgba8Unorm).is_none() {
            self.renderer.poll(&self.dev, &self.queue);
        }
        self.read(to.color())
    }
    pub fn read(&self, texture: &Texture) -> Vec<u8> {
        let size = texture.size();
        let row = (size.width * 4).next_multiple_of(COPY_BYTES_PER_ROW_ALIGNMENT);
        let buffer = self.dev.create_buffer(&BufferDescriptor {
            label: None,
            size: u64::from(row * size.height),
            usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = self.dev.create_command_encoder(&Default::default());
        encoder.copy_texture_to_buffer(
            texture.as_image_copy(),
            TexelCopyBufferInfo {
                buffer: &buffer,
                layout: TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: None },
            },
            size,
        );
        self.queue.submit([encoder.finish()]);
        buffer.map_async(MapMode::Read, .., |r| r.expect("mapped"));
        self.dev.poll(PollType::wait_indefinitely()).expect("the device works");
        let bytes = buffer.get_mapped_range(..).expect("mapped");
        bytes.chunks_exact(row as usize).flat_map(|r| r[..size.width as usize * 4].to_vec()).collect()
    }
}

pub fn save(path: &str, width: u32, height: u32, rgba: &[u8]) {
    let file = std::fs::File::create(path).unwrap_or_else(|e| panic!("{path}: {e}"));
    let mut png = png::Encoder::new(std::io::BufWriter::new(file), width, height);
    png.set_color(png::ColorType::Rgba);
    png.set_depth(png::BitDepth::Eight);
    png.write_header().expect("header").write_image_data(rgba).expect("pixels");
    eprintln!("wrote {path}");
}

/// These need a Vulkan driver: `cargo test -p oculum-preview -- --ignored --test-threads=1`.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::scenes;
    use oculum_scene::Script;
    use oculum_scene::gpu::{Quality, Slice};

    const SIZE: [u32; 2] = [240, 180];
    fn view(script: &Script, step: usize) -> View {
        View { camera: script.steps[step].camera, ids: true, ..Default::default() }
    }
    fn canvas(studio: &Studio) -> Canvas {
        studio.canvas(SIZE[0], SIZE[1])
    }
    /// Largest and mean difference of two pictures, in 8-bit steps.
    fn difference(a: &[u8], b: &[u8]) -> (u8, f32) {
        assert_eq!(a.len(), b.len());
        let d: Vec<u8> = a.iter().zip(b).map(|(a, b)| a.abs_diff(*b)).collect();
        (*d.iter().max().unwrap(), d.iter().map(|&v| v as f32).sum::<f32>() / d.len() as f32)
    }

    #[test]
    #[ignore = "needs a Vulkan driver"]
    fn drawing_in_slices_gives_the_same_picture() {
        let (scene, script) = scenes::bend();
        let studio = Studio::new();
        // The second step has a see-through part, which must blend once per pixel.
        for (step, quality) in [(1, Quality::DESKTOP), (0, Quality::LIGHT)] {
            let whole = View { quality, ..view(&script, step) };
            let sliced = View { slice: Some(Slice { triangles: 900, pixels: 9_000 }), ..whole.clone() };
            let gpu = studio.upload(&scene, &whole);
            let frame = script.frame(&scene, step, 2., None);
            let (a, b) = (canvas(&studio), canvas(&studio));
            let ids = studio.draw(&gpu, &frame, &whole, &a, 1);
            let sliced_ids = studio.draw(&gpu, &frame, &sliced, &b, 1);
            let (a, b) = (studio.read(a.color()), studio.read(b.color()));
            let (worst, mean) = difference(&a, &b);
            assert!(worst <= 2 && mean < 0.05, "step {step}: worst {worst}, mean {mean}");
            assert_eq!(ids, sliced_ids);
            assert!(a.chunks(4).any(|p| p[0] > 90), "the picture is not empty");
        }
    }

    #[test]
    #[ignore = "needs a Vulkan driver"]
    fn averages_settle_and_belong_to_their_canvas() {
        let (scene, script) = scenes::bend();
        let studio = Studio::new();
        let view = view(&script, 0);
        let gpu = studio.upload(&scene, &view);
        let poses = [2., 0.7].map(|t| script.frame(&scene, 0, t, None));
        // Two phases refined in turn, as for a beating heart.
        let pair = [canvas(&studio), canvas(&studio)];
        for _ in 0..4 {
            for (pose, canvas) in poses.iter().zip(&pair) {
                studio.draw(&gpu, pose, &view, canvas, 2);
            }
        }
        assert_eq!(pair.each_ref().map(Canvas::samples), [8, 8]);
        let alone = canvas(&studio);
        studio.draw(&gpu, &poses[0], &view, &alone, 8);
        assert!(difference(&studio.read(alone.color()), &studio.read(pair[0].color())).0 <= 2, "phases do not mix");
        let half = studio.read(alone.color());
        studio.draw(&gpu, &poses[0], &view, &alone, 8);
        assert!(alone.finished());
        let (_, mean) = difference(&half, &studio.read(alone.color()));
        assert!(mean < 1.2, "8 and 16 samples nearly agree: {mean}");
        // Another pose on the same canvas starts over.
        studio.draw(&gpu, &poses[1], &view, &alone, 2);
        assert_eq!(alone.samples(), 2);
    }

    #[test]
    #[ignore = "needs a Vulkan driver"]
    fn a_dissolving_part_mixes_with_what_is_under_it() {
        let (scene, script) = scenes::dissolve();
        let studio = Studio::new();
        let view = view(&script, 0);
        let gpu = studio.upload(&scene, &view);
        let shoot = |step, t| {
            let canvas = canvas(&studio);
            studio.draw(&gpu, &script.frame(&scene, step, t, None), &view, &canvas, 1);
            studio.read(canvas.color())
        };
        let (dark, bright) = (shoot(0, 0.), shoot(1, 0.));
        for t in [0.2, 0.5, 0.8] {
            let mixed = shoot(2, t);
            // How far each channel lies above the brighter of the two parts.
            let over = mixed.iter().zip(&dark).zip(&bright).map(|((m, d), b)| m.saturating_sub(*d.max(b)));
            let (worst, wrong) = over.fold((0, 0), |(worst, n), v| (v.max(worst), n + usize::from(v > 8)));
            assert!(wrong < 40, "{wrong} values paler than both parts at {t} s, by up to {worst}");
        }
    }

    #[test]
    #[ignore = "needs a Vulkan driver"]
    fn a_stopped_job_leaves_the_canvas_whole() {
        let (scene, script) = scenes::bend();
        let studio = Studio::new();
        let view = View { slice: Some(Slice { triangles: 2_000, pixels: 20_000 }), ..view(&script, 0) };
        let gpu = studio.upload(&scene, &view);
        let frame = |t| script.frame(&scene, 0, t, None);
        let shown = canvas(&studio);
        studio.draw(&gpu, &frame(0.), &view, &shown, 1);
        let before = studio.read(shown.color());
        let begin = |t, canvas: &Canvas| studio.renderer.begin(&studio.dev, &gpu, &frame(t), &view, canvas).expect("ready");
        let mut old = begin(1., &shown);
        for _ in 0..old.pieces().count() - 1 {
            old.step(&studio.dev, &studio.queue);
        }
        assert_eq!(difference(&before, &studio.read(shown.color())).0, 0, "all but the last step");
        let _new = begin(0., &shown);
        assert!(old.step(&studio.dev, &studio.queue).stopped);
        assert_eq!(difference(&before, &studio.read(shown.color())).0, 0, "after it was stopped");
    }

    #[test]
    #[ignore = "needs a Vulkan driver"]
    fn a_warped_picture_is_close_to_a_new_one() {
        let (scene, script) = scenes::tissue();
        let studio = Studio::new();
        let view = view(&script, 0);
        let gpu = studio.upload(&scene, &view);
        let frame = script.frame(&scene, 0, 0., None);
        let shown = canvas(&studio);
        studio.draw(&gpu, &frame, &view, &shown, 1);
        let same = studio.warp(&shown, &view.camera);
        let (_, mean) = difference(&same, &studio.read(shown.color()));
        assert!(mean < 0.7, "the same camera gives the same picture: {mean}");
        // About what a fast drag moves in two frames.
        let camera = view.camera.orbit(0.09, 0.05, -0.05, [0.; 2]);
        let real = canvas(&studio);
        studio.draw(&gpu, &frame, &View { camera, ..view.clone() }, &real, 1);
        let real = studio.read(real.color());
        let (stale, warped) = (studio.read(shown.color()), studio.warp(&shown, &camera));
        // The lamps turn with the camera, so brightness changes everywhere. Outlines tell whether
        // things are in the right place.
        let moved = |p: &[u8]| {
            let subject = |p: &[u8]| p[0] > 60;
            p.chunks(4).zip(real.chunks(4)).filter(|(a, b)| subject(a) != subject(b)).count()
        };
        let (before, after) = (moved(&stale), moved(&warped));
        assert!(before > 600 && after * 3 < before, "{after} pixels wrong, {before} without the warp");
        // The subject fills the middle, so nothing there may turn into backdrop or black.
        let dark = |p: &[u8]| {
            (0..SIZE[1])
                .flat_map(|y| (90..150).map(move |x| ((y * SIZE[0] + x) * 4) as usize))
                .filter(|&i| p[i] < 12 && p[i + 1] < 12)
                .count()
        };
        assert!(dark(&warped) <= dark(&real) + 5, "{} dark pixels, {} in the real picture", dark(&warped), dark(&real));
    }

    #[test]
    #[ignore = "needs a Vulkan driver"]
    fn labels_point_at_their_own_part() {
        let (scene, script) = scenes::tissue();
        let studio = Studio::new();
        let view = view(&script, 0);
        let gpu = studio.upload(&scene, &view);
        let frame = script.frame(&scene, 0, 0., None);
        let ids = studio.draw(&gpu, &frame, &view, &canvas(&studio), 1).expect("asked for");
        let spots = ids.spots(&[]);
        assert_eq!(spots.len(), 2);
        for s in &spots {
            assert_eq!(ids.pick(s.anchor[0], s.anchor[1], 0).unwrap().label, s.label);
            assert_eq!(frame.label[s.part], s.label);
        }
        assert_eq!(scene.parts[spots[0].part].key, "muscle-1");
    }
}
