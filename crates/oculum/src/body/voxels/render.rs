//! Orthographic cube splats. Parallel rays give every block the same footprint,
//! so intersect the cube only once per subpixel phase, not once per block.
use super::{Block, Camera, GROUPS};

#[derive(Default)]
pub(super) struct Frame {
    size: [usize; 2],
    hits: Vec<u32>,
    camera: Option<Camera>,
    selected: u16,
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

struct Footprint {
    dx: i32,
    dy: i32,
    shade: f32,
}

fn stamps(scale: f32, right: [f32; 3], down: [f32; 3], front: [f32; 3]) -> [Vec<Footprint>; 16] {
    let r = scale.ceil() as i32 + 1;
    std::array::from_fn(|phase| {
        let mut stamp = Vec::new();
        for dy in -r..=r {
            for dx in -r..=r {
                let x = (dx as f32 - (phase % 4) as f32 * 0.25) / scale;
                let y = (dy as f32 - (phase / 4) as f32 * 0.25) / scale;
                let mut near = f32::INFINITY;
                let mut far = f32::NEG_INFINITY;
                let mut light = 0.;
                for i in 0..3 {
                    let offset = right[i] * x + down[i] * y;
                    let half = 0.5 + 0.16 / scale;
                    let dir = front[i];
                    if dir.abs() < 1e-6 {
                        if offset.abs() > half {
                            far = f32::INFINITY;
                        }
                        continue;
                    }
                    let entry = (half - offset * dir.signum()) / dir.abs();
                    far = far.max((-half - offset * dir.signum()) / dir.abs());
                    if entry < near {
                        near = entry;
                        light =
                            0.69 + (dir * 0.24 - down[i] * 0.33 - right[i] * 0.14) * dir.signum();
                    }
                }
                if near >= far {
                    let rim = if (near - far) * scale < 0.7 && scale > 5. {
                        0.76
                    } else {
                        1.
                    };
                    stamp.push(Footprint {
                        dx,
                        dy,
                        shade: light * rim,
                    });
                }
            }
        }
        stamp
    })
}

impl Frame {
    pub(super) fn camera_reset(&mut self) {
        self.camera = None;
        self.hits.clear();
    }
    pub(super) fn hit(&self, x: f32, y: f32) -> Option<usize> {
        let [w, h] = self.size;
        if !(0. ..1.).contains(&x) || !(0. ..1.).contains(&y) {
            return None;
        }
        let index = (x * w as f32) as usize + (y * h as f32) as usize * w;
        (*self.hits.get(index)? as usize).checked_sub(1)
    }

    pub(super) fn paint(&mut self, v: &super::Viewer, w: f32, h: f32) {
        let factor = (900. / w.max(h)).min(1.5);
        let [w, h] = [w, h].map(|n| (n * factor).round().max(1.) as usize);
        let cam = v.camera;
        if self.size == [w, h] && self.camera == Some(cam) && self.selected == v.selected {
            return;
        }
        self.size = [w, h];
        self.camera = Some(cam);
        self.selected = v.selected;
        self.hits.clear();
        self.hits.resize(w * h, 0);
        let mut depths = vec![f32::NEG_INFINITY; w * h];
        let mut rgba = vec![0; w * h * 4];
        let [nx, ny, nz] = v.shape().map(|n| n as f32);
        let scale = (w as f32 / nx).min(h as f32 / ny) * 0.84 * cam.zoom;
        let (sy, cy) = cam.angles[0].sin_cos();
        let (sp, cp) = cam.angles[1].sin_cos();
        let right = [cy, 0., sy];
        let down = [-sy * sp, -cp, cy * sp];
        let front = [-sy * cp, sp, cy * cp];
        let stamps = stamps(scale, right, down, front);
        let centre = [(0.5 + cam.pan[0]) * w as f32, (0.5 + cam.pan[1]) * h as f32];
        for (i, &Block { pos, part, group }) in v.surface.iter().enumerate() {
            let [x, y, z] = pos.map(f32::from);
            let p = [x + 0.5 - nx * 0.5, y + 0.5 - ny * 0.5, z + 0.5 - nz * 0.5];
            let x = ((centre[0] + scale * dot(p, right)) * 4.).round() as i32;
            let y = ((centre[1] + scale * dot(p, down)) * 4.).round() as i32;
            let phase = (x & 3) + 4 * (y & 3);
            let (x, y) = (x >> 2, y >> 2);
            let margin = scale.ceil() as i32 + 1;
            if x < -margin || y < -margin || x >= w as i32 + margin || y >= h as i32 + margin {
                continue;
            }
            let depth = dot(p, front);
            let color = if part == v.selected {
                0xffec6c
            } else {
                GROUPS[group].1
            };
            let tint = (0.90 + f32::from(part % 11) * 0.016) * (0.94 + 0.27 * depth / nz);
            for pixel in &stamps[phase as usize] {
                let px = (x + pixel.dx) as usize;
                let py = (y + pixel.dy) as usize;
                if px >= w || py >= h {
                    continue;
                }
                let j = py * w + px;
                if depths[j] >= depth {
                    continue;
                }
                depths[j] = depth;
                self.hits[j] = i as u32 + 1;
                let light = pixel.shade * tint;
                let channel = |shift: u32| (((color >> shift) & 255) as f32 * light) as u8;
                rgba[j * 4..j * 4 + 4].copy_from_slice(&[channel(16), channel(8), channel(0), 255]);
            }
        }
        v.image.set(w as u32, h as u32, rgba);
    }
}
