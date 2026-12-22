//! A small rasteriser on the CPU. It draws what the renderer would show, without its finish: which
//! part is in front at each pixel, how far away, from which side, and roughly how bright.
use oculum_scene::math::{V3, v3};
use oculum_scene::script::{Camera, Frame};
use oculum_scene::{Scene, Vertex};
use rayon::prelude::*;

pub const NONE: u16 = u16::MAX;

/// A scene with its vertices unpacked.
pub struct Model<'a> {
    pub scene: &'a Scene,
    pub shapes: Vec<Shape>,
}
pub struct Shape {
    pub v: Vec<Vertex>,
    pub f: Vec<[u32; 3]>,
    pub tool: bool,
    pub albedo: V3,
    pub metal: f32,
}
impl<'a> Model<'a> {
    pub fn new(scene: &'a Scene) -> Model<'a> {
        let shapes = scene.parts.par_iter().map(|p| {
            let m = &scene.materials[p.material as usize];
            let i = &scene.indices[p.first_index as usize..(p.first_index + p.indices) as usize];
            let held = ["guide", "pins", "implant", "trial", "retractor", "tracker"].iter().any(|k| p.key.starts_with(k));
            Shape {
                v: (0..p.vertices).map(|k| scene.vertex(p, k)).collect(),
                f: i.chunks_exact(3).map(|t| [t[0], t[1], t[2]]).collect(),
                tool: !held && (m.key.starts_with("instrument") || m.key == "saw-blade"),
                albedo: m.albedo.into(),
                metal: m.metal,
            }
        }).collect();
        Model { scene, shapes }
    }
}

/// The camera as a set of axes. `scale` turns a slope into pixels.
#[derive(Clone, Copy)]
pub struct Lens {
    pub eye: V3,
    pub right: V3,
    pub up: V3,
    pub ahead: V3,
    pub scale: f32,
    pub half: [f32; 2],
}
impl Lens {
    pub fn new(c: &Camera, w: usize, h: usize) -> Lens {
        let ahead = (c.target - c.eye).unit();
        let right = ahead.cross(c.up).unit_or(V3::X);
        Lens { eye: c.eye, right, up: right.cross(ahead), ahead, scale: h as f32 * 0.5 / (c.fov.to_radians() * 0.5).tan(), half: [w as f32 * 0.5, h as f32 * 0.5] }
    }
    /// Pixel x, y and distance ahead.
    pub fn see(&self, p: V3) -> V3 {
        let q = p - self.eye;
        let z = q.dot(self.ahead);
        let k = self.scale / z.max(1.);
        v3(self.half[0] + q.dot(self.right) * k, self.half[1] - q.dot(self.up) * k, z)
    }
}

pub struct Picture {
    /// The solid part in front at each pixel.
    pub id: Vec<u16>,
    pub depth: Vec<f32>,
    /// The surface in front is seen from behind: a hole, or the camera is inside something.
    pub inside: Vec<bool>,
    /// A see-through part lies over this pixel.
    pub veil: Vec<bool>,
    /// Linear light.
    pub light: Vec<V3>,
    pub lens: Lens,
}

/// Where the points of a part are at a moment.
pub fn placed(shape: &Shape, frame: &Frame) -> Vec<V3> {
    shape.v.iter().map(|v| {
        let (mut p, mut k) = (V3::ZERO, 0);
        while k < 4 {
            if v.weights[k] > 0. {
                p = p + frame.joints[v.joints[k] as usize].apply(v.pos) * v.weights[k];
            }
            k += 1;
        }
        p
    }).collect()
}

/// Lamps fixed to the camera, as in the studio of the renderer: x right, y up, z towards the viewer.
fn lit(n: V3, open: f32, albedo: V3, metal: f32) -> V3 {
    const KEY: V3 = v3(-0.48, 0.62, 0.62);
    const FILL: V3 = v3(0.70, 0.10, 0.70);
    let key = n.dot(KEY).max(0.) * (0.45 + 0.55 * open);
    let fill = n.dot(FILL).max(0.) * 0.22;
    let sky = (0.16 + 0.10 * n.y) * open;
    let half = (KEY + V3::Z).unit();
    let shine = n.dot(half).max(0.).powi(if metal > 0.5 { 14 } else { 40 }) * if metal > 0.5 { 0.9 } else { 0.10 };
    albedo * (key + fill + sky) + (if metal > 0.5 { albedo } else { v3(1., 1., 1.) }) * shine
}

pub fn draw(m: &Model, frame: &Frame, w: usize, h: usize) -> Picture {
    let lens = Lens::new(&frame.camera, w, h);
    let n = w * h;
    let mut out = Picture { id: vec![NONE; n], depth: vec![f32::MAX; n], inside: vec![false; n], veil: vec![false; n], light: vec![v3(0.004, 0.005, 0.007); n], lens };
    let mut veils = vec![];
    // Solid parts first, then see-through ones over them.
    let order = (0..m.shapes.len()).filter(|&i| frame.opacity[i] >= 0.5).chain((0..m.shapes.len()).filter(|&i| frame.opacity[i] > 0.02 && frame.opacity[i] < 0.5));
    for i in order {
        let (shape, solid) = (&m.shapes[i], frame.opacity[i] >= 0.5);
        let world = placed(shape, frame);
        let seen: Vec<V3> = world.iter().map(|&p| lens.see(p)).collect();
        let shade: Vec<V3> = shape.v.iter().map(|v| {
            let mut n = V3::ZERO;
            for k in 0..4 {
                if v.weights[k] > 0. {
                    n = n + frame.joints[v.joints[k] as usize].normal(v.normal) * v.weights[k];
                }
            }
            let n = n.unit_or(V3::Y);
            lit(v3(n.dot(lens.right), n.dot(lens.up), -n.dot(lens.ahead)), v.open, shape.albedo, shape.metal)
        }).collect();
        for t in &shape.f {
            let [a, b, c] = t.map(|k| seen[k as usize]);
            if a.z < 2. || b.z < 2. || c.z < 2. {
                continue;
            }
            let area = (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x);
            if area == 0. {
                continue;
            }
            // Counter-clockwise from outside; pixel rows run downwards.
            let back = area > 0.;
            let (x0, x1) = (a.x.min(b.x).min(c.x), a.x.max(b.x).max(c.x));
            let (y0, y1) = (a.y.min(b.y).min(c.y), a.y.max(b.y).max(c.y));
            if x1 < 0. || y1 < 0. || x0 >= w as f32 || y0 >= h as f32 {
                continue;
            }
            let k = 1. / area;
            let rows = (y0 - 0.5).ceil().max(0.) as i32..=((y1 - 0.5).floor() as i32).min(h as i32 - 1);
            let columns = (x0 - 0.5).ceil().max(0.) as i32..=((x1 - 0.5).floor() as i32).min(w as i32 - 1);
            for y in rows {
                for x in columns.clone() {
                    let (x, y) = (x as usize, y as usize);
                    let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                    let u = ((b.x - px) * (c.y - py) - (b.y - py) * (c.x - px)) * k;
                    let v = ((c.x - px) * (a.y - py) - (c.y - py) * (a.x - px)) * k;
                    let q = 1. - u - v;
                    if u < 0. || v < 0. || q < 0. {
                        continue;
                    }
                    let z = a.z * u + b.z * v + c.z * q;
                    let at = y * w + x;
                    if z >= out.depth[at] {
                        continue;
                    }
                    let light = shade[t[0] as usize] * u + shade[t[1] as usize] * v + shade[t[2] as usize] * q;
                    if solid {
                        out.depth[at] = z;
                        out.id[at] = i as u16;
                        out.inside[at] = back;
                        out.light[at] = light;
                    } else if !back {
                        veils.push((at, i as u16, z, light));
                    }
                }
            }
        }
    }
    // Only the nearest surface of a see-through part counts.
    veils.sort_by(|a, b| a.0.cmp(&b.0).then(b.2.total_cmp(&a.2)));
    for (k, v) in veils.iter().enumerate() {
        if veils.get(k + 1).is_some_and(|n| n.0 == v.0 && n.1 == v.1) {
            continue;
        }
        out.veil[v.0] = true;
        let o = frame.opacity[v.1 as usize];
        out.light[v.0] = out.light[v.0] * (1. - o) + v.3 * o;
    }
    out
}

impl Picture {
    pub fn rgb(&self) -> Vec<u8> {
        self.light.iter().flat_map(|c| [c.x, c.y, c.z].map(|v| (display(v) * 255.).round() as u8)).collect()
    }
}
/// Brightness as shown on a screen, with a soft shoulder.
pub fn display(v: f32) -> f32 {
    let v = (v * 1.15).max(0.);
    let v = v * (1. + v * 0.12) / (1. + v * 0.62);
    v.clamp(0., 1.).powf(1. / 2.2)
}
