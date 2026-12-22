//! Runs the renderer on a native device.
use oculum_scene::gpu::{IdMap, Renderer, SceneGpu, View};
use oculum_scene::{Frame, Scene};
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

pub struct Studio {
    pub dev: Device,
    pub queue: Queue,
    pub renderer: Renderer,
}
impl Studio {
    pub fn new() -> Studio {
        let instance = Instance::new(InstanceDescriptor {
            backends: Backends::VULKAN,
            ..InstanceDescriptor::new_without_display_handle()
        });
        let adapter = wait(instance.request_adapter(&Default::default())).expect("a Vulkan adapter (see the README)");
        // Default WebGPU limits and no optional features, like the browser.
        let (dev, queue) = wait(adapter.request_device(&Default::default())).expect("a device");
        eprintln!("device: {}", adapter.get_info().name);
        let renderer = Renderer::new(&dev, &queue);
        Studio { dev, queue, renderer }
    }
    pub fn upload(&self, scene: &Scene, view: &View) -> SceneGpu {
        let mut gpu = self.renderer.upload(&self.dev, &self.queue, scene, &view.quality);
        while gpu.feed(&self.queue, scene, 4 << 20) < 1. {}
        gpu
    }
    /// Draws one picture, averaging `samples` of them when more than one. With 0, `view.sample`
    /// is passed on as it is.
    pub fn draw(&self, scene: &SceneGpu, frame: &Frame, view: &View, samples: u32) -> (Vec<u8>, Option<IdMap>) {
        let mut out = None;
        let mut compile = std::time::Duration::ZERO;
        let start = std::time::Instant::now();
        let turns = match samples {
            0 => view.sample..view.sample + 1,
            1 => 0..1,
            n => 1..n + 1,
        };
        for sample in turns {
            let view = View { sample, ..view.clone() };
            let waiting = std::time::Instant::now();
            let mut job = loop {
                if let Some(job) = self.renderer.begin(&self.dev, scene, frame, &view) {
                    break job;
                }
                if let Some(error) = self.renderer.error() {
                    panic!("{error}");
                }
                self.renderer.poll(&self.dev, &self.queue);
            };
            compile += waiting.elapsed();
            while !job.step(&self.dev, &self.queue).finished() {
                self.dev.poll(PollType::wait_indefinitely()).expect("the device works");
            }
            self.dev.poll(PollType::wait_indefinitely()).expect("the device works");
            out = Some(job);
        }
        eprintln!("start-up {:.1} s, drawing {:.1} s", compile.as_secs_f32(), (start.elapsed() - compile).as_secs_f32());
        let mut job = out.expect("at least one sample");
        let pixels = self.read(job.output());
        let ids = job.take_ids().map(|read| loop {
            self.dev.poll(PollType::wait_indefinitely()).expect("the device works");
            if let Some(map) = read.get() {
                break map.expect("ids come back");
            }
        });
        (pixels, ids)
    }
    fn read(&self, texture: &Texture) -> Vec<u8> {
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
    use oculum_scene::gpu::{Quality, Slice};

    fn view(script: &oculum_scene::Script, step: usize) -> View {
        View { width: 240, height: 180, camera: script.steps[step].camera, ids: true, ..Default::default() }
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
            let (a, ids) = studio.draw(&gpu, &frame, &whole, 1);
            let (b, sliced_ids) = studio.draw(&gpu, &frame, &sliced, 1);
            let (worst, mean) = difference(&a, &b);
            assert!(worst <= 2 && mean < 0.05, "step {step}: worst {worst}, mean {mean}");
            assert_eq!(ids, sliced_ids);
            assert!(a.chunks(4).any(|p| p[0] > 90), "the picture is not empty");
        }
    }

    #[test]
    #[ignore = "needs a Vulkan driver"]
    fn a_still_picture_settles_and_a_change_starts_again() {
        let (scene, script) = scenes::bend();
        let studio = Studio::new();
        let view = view(&script, 0);
        let gpu = studio.upload(&scene, &view);
        let still = script.frame(&scene, 0, 2., None);
        let (few, _) = studio.draw(&gpu, &still, &view, 8);
        let (more, _) = studio.draw(&gpu, &still, &view, 16);
        assert!(difference(&few, &more).1 < 1., "8 and 16 samples nearly agree");
        // Asking to add to the average of another pose must not mix the two.
        let moved = script.frame(&scene, 0, 0.5, None);
        let (fresh, _) = studio.draw(&gpu, &moved, &view, 1);
        let (_, _) = studio.draw(&gpu, &still, &view, 4);
        let (asked, _) = studio.draw(&gpu, &moved, &View { sample: 5, ..view.clone() }, 0);
        assert!(difference(&fresh, &asked).0 <= 2);
    }

    #[test]
    #[ignore = "needs a Vulkan driver"]
    fn a_new_job_stops_the_old_one_and_keeps_its_picture() {
        let (scene, script) = scenes::bend();
        let studio = Studio::new();
        let view = View { slice: Some(Slice { triangles: 2_000, pixels: 20_000 }), ..view(&script, 0) };
        let gpu = studio.upload(&scene, &view);
        let frame = |t| script.frame(&scene, 0, t, None);
        let (first, _) = studio.draw(&gpu, &frame(0.), &view, 1);
        let mut old = studio.renderer.begin(&studio.dev, &gpu, &frame(1.), &view).expect("ready");
        old.step(&studio.dev, &studio.queue);
        let mut new = studio.renderer.begin(&studio.dev, &gpu, &frame(0.), &view).expect("ready");
        assert!(old.step(&studio.dev, &studio.queue).stopped);
        while !new.step(&studio.dev, &studio.queue).finished() {}
        assert!(difference(&first, &studio.read(new.output())).0 <= 2, "nothing of the stopped job is left");
    }

    #[test]
    #[ignore = "needs a Vulkan driver"]
    fn labels_point_at_their_own_part() {
        let (scene, script) = scenes::tissue();
        let studio = Studio::new();
        let view = view(&script, 0);
        let gpu = studio.upload(&scene, &view);
        let frame = script.frame(&scene, 0, 0., None);
        let (_, ids) = studio.draw(&gpu, &frame, &view, 1);
        let ids = ids.expect("asked for");
        let spots = ids.spots(&[]);
        assert_eq!(spots.len(), 2);
        for s in &spots {
            assert_eq!(ids.pick(s.anchor[0], s.anchor[1], 0).unwrap().label, s.label);
            assert_eq!(frame.label[s.part], s.label);
        }
        assert_eq!(scene.parts[spots[0].part].key, "muscle-1");
    }
}
