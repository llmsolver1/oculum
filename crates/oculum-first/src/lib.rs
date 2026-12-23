//! Short-lived, CPU-only view of the body, for the time until the GPU renderer has a frame.
//! It unpacks the survey once; the GPU renderer then takes the unpacked file from here.
use oculum_mesh::{STRIDE, survey};
use std::cell::RefCell;

pub mod compact;

pub const LAYERS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/layers.bin"));
const MAX_BYTES: usize = 16 * 1024 * 1024;
const MAX_SIDE: usize = 2048;

/// What to draw: the same numbers the GPU renderer gets, so both show the same picture.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct View {
    pub centre: [f32; 3],
    /// Half the height of the view, in metres.
    pub half: f32,
    pub yaw: f32,
    pub pitch: f32,
    /// Offset of the centre, in half views.
    pub pan: [f32; 2],
    /// One bit per layer. The skin outline (14) is always drawn.
    pub layers: u32,
}

/// The bit of `View::layers` for the female body.
pub const FEMALE: u32 = 1 << 31;

impl View {
    /// The first view of the atlas on a wide or a phone screen.
    pub fn home(phone: bool) -> Self {
        Self {
            centre: [0., 0.88, 0.],
            half: if phone { 1.02 * 1.16 } else { 1.02 },
            yaw: 0.,
            pitch: 0.,
            pan: [0., if phone { -0.04 } else { 0. }],
            layers: !FEMALE,
        }
    }
}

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
    /// The light on the other side of the surface.
    behind: f32,
    away: bool,
}

#[derive(Default)]
pub struct Scene {
    /// The downloaded file, then the unpacked survey.
    pub input: Vec<u8>,
    vertices: Vec<Vertex>,
    points: Vec<Point>,
    triangles: Vec<([u32; 3], u8)>,
    depth: Vec<f32>,
    pub rgba: Vec<u8>,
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
    pub fn prepare(&mut self) -> Option<()> {
        self.triangles.clear();
        self.vertices.clear();
        if let Some(survey) = compact::unpack(&self.input) {
            self.input = survey;
        }
        let bytes = &self.input;
        let layout = survey(bytes, LAYERS.len() - 1)?;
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

    pub fn draw(&mut self, w: usize, h: usize, view: &View) -> Option<()> {
        let View { centre: [cx, cy, cz], half, yaw, pitch, pan, layers } = *view;
        if w == 0
            || h == 0
            || w > MAX_SIDE
            || h > MAX_SIDE
            || ![cx, cy, cz, yaw, pitch, pan[0], pan[1]].iter().all(|v| v.is_finite())
            || !(0.001..100.).contains(&half)
            || self.triangles.is_empty()
        {
            return None;
        }
        self.rgba.resize(w * h * 4, 0);
        self.rgba.fill(0);
        self.depth.resize(w * h, f32::NEG_INFINITY);
        self.depth.fill(f32::NEG_INFINITY);
        let (sin_yaw, cos_yaw) = yaw.sin_cos();
        let (sp, cp) = pitch.sin_cos();
        let rotate = |[x, y, z]: [f32; 3]| {
            let d = x * sin_yaw + z * cos_yaw;
            [x * cos_yaw - z * sin_yaw, y * cp - d * sp, y * sp + d * cp]
        };
        let scale = h as f32 / (2. * half);
        let across = w as f32 * (0.5 + 0.5 * pan[0]);
        let down = h as f32 * (0.5 - 0.5 * pan[1]);
        for (p, v) in self.points.iter_mut().zip(&self.vertices) {
            let [x, y, z] = rotate([v.pos[0] - cx, v.pos[1] - cy, v.pos[2] - cz]);
            let [a, b, c] = rotate(v.normal);
            let lit = 0.74 * c + 0.52 * b - 0.42 * a;
            let shade = |lit: f32| 0.39 + 0.73 * lit.max(0.) + 0.16 * (1. - c.abs());
            *p = Point {
                x: x * scale + across,
                y: down - y * scale,
                z,
                light: shade(lit),
                behind: shade(-lit),
                away: c < 0.,
            };
        }
        let other = if layers & FEMALE == 0 { 64 } else { 32 };
        for &([i, j, k], kind) in &self.triangles {
            if kind & other != 0 {
                continue;
            }
            let layer = kind & 31;
            // Kinds above 15 are organs coloured apart from the rest of the digestive layer.
            if layer != 14 && layers & (1 << if layer > 15 { 8 } else { layer }) == 0 {
                continue;
            }
            let mut corners = [i, j, k].map(|n| self.points[n as usize]);
            // In the simplified survey the far wall of a thin organ can come through the near
            // one. Light it from this side too, or it looks like a hole.
            if corners.iter().all(|p| p.away) {
                corners.iter_mut().for_each(|p| p.light = p.behind);
            }
            let [a, b, c] = corners;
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

/// The unpacked survey and its length, for the GPU renderer. Valid after `prepare`.
#[unsafe(no_mangle)]
pub extern "C" fn survey_at() -> *const u8 {
    VIEW.with_borrow(|s| s.input.as_ptr())
}

#[unsafe(no_mangle)]
pub extern "C" fn survey_len() -> usize {
    VIEW.with_borrow(|s| s.input.len())
}

/// Free the unpacked survey once it has been handed over.
#[unsafe(no_mangle)]
pub extern "C" fn release() {
    VIEW.with_borrow_mut(|s| s.input = Vec::new());
}

#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)] // A plain C signature for JavaScript.
pub extern "C" fn draw(
    w: usize, h: usize, x: f32, y: f32, z: f32, half: f32, yaw: f32, pitch: f32, px: f32, py: f32, layers: u32,
) -> *const u8 {
    let view = View { centre: [x, y, z], half, yaw, pitch, pan: [px, py], layers };
    VIEW.with_borrow_mut(|s| {
        if s.draw(w, h, &view).is_some() {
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
        for (w, h, phone) in [(390, 844, true), (1024, 690, false)] {
            let home = View::home(phone);
            scene.draw(w, h, &home).unwrap();
            let count = |s: &Scene, a: u8| s.rgba.as_chunks::<4>().0.iter().filter(|p| p[3] == a).count();
            assert!(count(&scene, 255) > 5000 && count(&scene, 56) > 5000);
            let front = scene.rgba.clone();
            let solid = count(&scene, 255);
            scene.draw(w, h, &View { yaw: 1.1, pitch: 0.07, ..home }).unwrap();
            assert!(count(&scene, 255) > 3000);
            assert_ne!(front, scene.rgba);
            // No dark patches: the inside of an organ is lit like its outside.
            scene.draw(w, h, &View { layers: 1 << 7, ..home }).unwrap();
            let lungs = scene.rgba.as_chunks::<4>().0.iter().filter(|p| p[3] == 255);
            let (dark, all) = lungs.fold((0, 0), |(d, n), p| (d + usize::from(p[0] < 95), n + 1));
            assert!(all > 1000 && dark * 200 < all, "{dark} of {all}");
            // Only the vessels: less tissue, the same outline.
            scene.draw(w, h, &View { layers: 1 << 3 | 1 << 4, ..home }).unwrap();
            assert!((1000..solid).contains(&count(&scene, 255)));
            assert!(count(&scene, 56) > 5000);
        }
    }

    #[test]
    fn invalid_inputs_never_publish_pixels() {
        assert!(reserve(MAX_BYTES + 1).is_null());
        assert!(!reserve(12).is_null());
        assert!(!prepare());
        for (w, half) in [(1280, 1.), (usize::MAX, 1.), (1280, 0.), (1280, f32::NAN)] {
            assert!(draw(w, 500, 0., 0.88, 0., half, 0., 0., 0., 0., u32::MAX).is_null());
        }
    }
}
