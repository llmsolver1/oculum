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
    /// Draws one picture, averaging `samples` of them when more than one.
    pub fn draw(&self, scene: &SceneGpu, frame: &Frame, view: &View, samples: u32) -> (Vec<u8>, Option<IdMap>) {
        let mut out = None;
        let mut compile = std::time::Duration::ZERO;
        let start = std::time::Instant::now();
        for sample in if samples > 1 { 1..samples + 1 } else { 0..1 } {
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
