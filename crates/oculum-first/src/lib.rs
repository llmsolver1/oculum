//! Short-lived, CPU-only overview. The WebGPU studio reuses the same OCS1
//! download and takes over drawing and picking when its pipelines are ready.
use oculum_mesh::{STRIDE, survey};
use std::cell::RefCell;

const LAYERS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/layers.bin"));
const MAX_BYTES: usize = 16 * 1024 * 1024;
const MAX_SIDE: usize = 2048;

#[derive(Clone, Copy)]
struct Vertex {
    pos: [f32; 3],
    normal: [f32; 3],
}

#[derive(Clone, Copy, Default)]
struct Point {
    x: f32,
    y: f32,
    z: f32,
    light: f32,
}

#[derive(Default)]
struct Scene {
    input: Vec<u8>,
    vertices: Vec<Vertex>,
    points: Vec<Point>,
    triangles: Vec<([u32; 3], u8)>,
    depth: Vec<f32>,
    rgba: Vec<u8>,
}

fn colour(layer: u8) -> [f32; 3] {
    match layer {
        3 => [222., 64., 56.],
        4 => [60., 108., 186.],
        5 => [183., 64., 58.],
        6 => [219., 169., 149.],
        7 => [209., 143., 132.],
        8 => [229., 159., 116.],
        9 => [168., 80., 68.],
        10 => [239., 168., 82.],
        11 => [111., 157., 104.],
        15 => [239., 196., 104.],
        16 => [154., 69., 54.],
        17 => [222., 132., 116.],
        _ => [208., 170., 137.],
    }
}

impl Scene {
    fn prepare(&mut self) -> Option<()> {
        self.triangles.clear();
        self.vertices.clear();
        let bytes = std::mem::take(&mut self.input);
        let layout = survey(&bytes, LAYERS.len() - 1)?;
        for v in bytes[layout.vertices].chunks_exact(STRIDE) {
            let pos = std::array::from_fn(|i| {
                f32::from_le_bytes(v[i * 4..i * 4 + 4].try_into().unwrap())
            });
            if !pos.iter().all(|v| v.is_finite() && v.abs() < 4.) {
                return None;
            }
            let normal = std::array::from_fn(|i| {
                let at = 12 + i * 2;
                i16::from_le_bytes([v[at], v[at + 1]]) as f32 / 32767.
            });
            self.vertices.push(Vertex { pos, normal });
        }
        let indices = &bytes[layout.indices];
        for (id, range) in layout.draws {
            let layer = LAYERS[id];
            if layer == 0 {
                continue;
            }
            let span = &indices[range.start as usize * 4..range.end as usize * 4];
            self.triangles.extend(span.chunks_exact(12).map(|t| {
                let ids = std::array::from_fn(|i| {
                    u32::from_le_bytes(t[i * 4..i * 4 + 4].try_into().unwrap())
                });
                (ids, layer)
            }));
        }
        self.points.resize(self.vertices.len(), Point::default());
        (!self.triangles.is_empty()).then_some(())
    }

    fn draw(&mut self, w: usize, h: usize, yaw: f32, pitch: f32, compact: bool) -> Option<()> {
        if w == 0
            || h == 0
            || w > MAX_SIDE
            || h > MAX_SIDE
            || !yaw.is_finite()
            || !pitch.is_finite()
            || self.triangles.is_empty()
        {
            return None;
        }
        self.rgba.resize(w * h * 4, 0);
        self.rgba.fill(0);
        self.depth.resize(w * h, f32::NEG_INFINITY);
        self.depth.fill(f32::NEG_INFINITY);
        let (sy, cy) = yaw.sin_cos();
        let (sp, cp) = pitch.sin_cos();
        let rotate = |[x, y, z]: [f32; 3]| {
            let d = x * sy + z * cy;
            [x * cy - z * sy, y * cp - d * sp, y * sp + d * cp]
        };
        let half = if compact { 1.02 * 1.16 } else { 1.02 };
        let scale = h as f32 / (2. * half);
        let centre = h as f32 * if compact { 0.52 } else { 0.5 };
        for (p, v) in self.points.iter_mut().zip(&self.vertices) {
            let [x, y, z] = rotate([v.pos[0], v.pos[1] - 0.88, v.pos[2]]);
            let [a, b, c] = rotate(v.normal);
            let lit = (0.74 * c + 0.52 * b - 0.42 * a).max(0.);
            *p = Point {
                x: x * scale + w as f32 * 0.5,
                y: centre - y * scale,
                z,
                light: 0.39 + 0.73 * lit + 0.16 * (1. - c.abs()),
            };
        }
        for &([i, j, k], layer) in &self.triangles {
            let [a, b, c] = [i, j, k].map(|n| self.points[n as usize]);
            let (dx, dy, ex, ey) = (b.x - a.x, b.y - a.y, c.x - a.x, c.y - a.y);
            let det = dx * ey - dy * ex;
            if det.abs() < 0.00001 {
                continue;
            }
            let x0 = (a.x.min(b.x).min(c.x) as usize).min(w);
            let x1 = (a.x.max(b.x).max(c.x).ceil() as usize).min(w);
            let y0 = (a.y.min(b.y).min(c.y) as usize).min(h);
            let y1 = (a.y.max(b.y).max(c.y).ceil() as usize).min(h);
            let rgb = colour(layer);
            let inverse = det.recip();
            for y in y0..y1 {
                let py = y as f32 + 0.5 - a.y;
                for x in x0..x1 {
                    let px = x as f32 + 0.5 - a.x;
                    let u = (px * ey - py * ex) * inverse;
                    let v = (py * dx - px * dy) * inverse;
                    if u < 0. || v < 0. || u + v > 1. {
                        continue;
                    }
                    let t = 1. - u - v;
                    // The silhouette is drawn behind the internal anatomy.
                    let depth = a.z * t + b.z * u + c.z * v - if layer == 14 { 10. } else { 0. };
                    let index = y * w + x;
                    if depth <= self.depth[index] {
                        continue;
                    }
                    self.depth[index] = depth;
                    let l = a.light * t + b.light * u + c.light * v;
                    self.rgba[index * 4..index * 4 + 4].copy_from_slice(&[
                        (l * rgb[0]) as u8,
                        (l * rgb[1]) as u8,
                        (l * rgb[2]) as u8,
                        if layer == 14 { 56 } else { 255 },
                    ]);
                }
            }
        }
        Some(())
    }
}

thread_local! { static VIEW: RefCell<Scene> = RefCell::default(); }

// Each exported pointer is borrowed until the next call on this worker.
#[unsafe(no_mangle)]
pub extern "C" fn reserve(bytes: usize) -> *mut u8 {
    if bytes == 0 || bytes > MAX_BYTES {
        return std::ptr::null_mut();
    }
    VIEW.with_borrow_mut(|s| {
        s.input.resize(bytes, 0);
        s.input.as_mut_ptr()
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn prepare() -> bool {
    VIEW.with_borrow_mut(|s| s.prepare().is_some())
}

#[unsafe(no_mangle)]
pub extern "C" fn draw(w: usize, h: usize, yaw: f32, pitch: f32, compact: bool) -> *const u8 {
    VIEW.with_borrow_mut(|s| {
        if s.draw(w, h, yaw, pitch, compact).is_some() {
            s.rgba.as_ptr()
        } else {
            std::ptr::null()
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    #[test]
    fn survey_is_visible_and_rotates() {
        let mut scene = Scene::default();
        let src = include_bytes!("../../../apps/web/anatomy/survey-home.mesh");
        flate2::read::GzDecoder::new(&src[..])
            .read_to_end(&mut scene.input)
            .unwrap();
        assert!(scene.input.len() < MAX_BYTES);
        scene.prepare().unwrap();
        for (w, h, compact) in [(390, 844, true), (1024, 690, false)] {
            scene.draw(w, h, 0., 0., compact).unwrap();
            let count = |s: &Scene, a: u8| s.rgba.chunks_exact(4).filter(|p| p[3] == a).count();
            assert!(count(&scene, 255) > 5000 && count(&scene, 56) > 5000);
            let front = scene.rgba.clone();
            scene.draw(w, h, 1.1, 0.07, compact).unwrap();
            assert!(count(&scene, 255) > 3000);
            assert_ne!(front, scene.rgba);
        }
    }

    #[test]
    fn invalid_inputs_never_publish_pixels() {
        assert!(reserve(MAX_BYTES + 1).is_null());
        assert!(!reserve(12).is_null());
        assert!(!prepare());
        assert!(draw(1280, 800, 0., 0., false).is_null());
        assert!(draw(usize::MAX, 500, 0., 0., false).is_null());
    }
}
