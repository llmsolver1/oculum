//! Draws the atlas meshes on the CPU: the body, its systems, single organs and sections. For
//! devices without a GPU, or with one that is only simulated, where every picture of the GPU
//! renderer would hold up the whole browser.
//!
//! It takes the same numbers as `body/model.wgsl` and follows it in outline: camera, colours,
//! context, cut faces and the lights of the studio. It leaves out the fine relief of tissue and
//! everything that moves. A picture is drawn in short steps, so a worker can listen in between.
pub mod guide;
pub mod sheet;

use oculum_mesh::{Layout, STRIDE};
use std::ops::Range;

/// Bits of a part's word in [`Job::colors`], as in the shader.
pub const GHOST: u32 = 0x8000_0000;
pub const SECTION: u32 = 0x4000_0000;
const PAINT: u32 = 0xff_ffff;
const SHELL: u32 = 0x5b7c95;
const BONE: u32 = 0xf4deb5;
const KEY: V3 = [-0.385, 0.567, 0.728];
/// Vessels thinner than a pixel grow by this share of one, so that they do not fall apart. Muscles and
/// sheets of tendon do not: at a sharp crease both sides would move apart, and what lies behind shows.
const GROWTH: f32 = 0.3;

type V3 = [f32; 3];
fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn unit(a: V3) -> V3 {
    let l = dot(a, a).sqrt().max(1e-9);
    a.map(|v| v / l)
}
fn mix(a: V3, b: V3, k: f32) -> V3 {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * k)
}
fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}
fn rgb(word: u32) -> V3 {
    [word >> 16 & 255, word >> 8 & 255, word & 255].map(|v| v as f32 / 255.)
}

/// What to draw.
#[derive(Clone, Debug)]
pub struct Job {
    pub size: [usize; 2],
    /// The uniforms of the GPU renderer: centre and half height, yaw, pitch, aspect and the place
    /// of the cut, its axis, the ids under the pointer and selected, style, pan, …
    pub view: [f32; 24],
    /// Tint around an open organ, and how open it is.
    pub mood: [f32; 4],
    /// Normal of an oblique cut, or zero.
    pub slope: V3,
    /// A word per part, then as many opacities.
    pub colors: Vec<u32>,
    pub dimmed: Vec<usize>,
    /// Corneas with an iris to see through them: their middle and one over their width and height.
    pub irises: Vec<(usize, [f32; 4])>,
    pub vignette: f32,
    /// Where text lies over the picture: width and height in points, end of the list, start of the
    /// card. Bright parts are darkened there. Zero: nowhere.
    pub contrast: [f32; 4],
    /// No background: the picture has transparent pixels.
    pub cutout: bool,
    /// With `cutout`: the outline of the skin and the shadow on the floor stay, half transparent.
    pub veil: bool,
    /// Part of a pixel by which this sample is shifted, and which sample it is.
    pub shift: [f32; 2],
    pub sample: u32,
}
/// A mesh pack, unpacked.
pub struct Pack {
    pub data: Vec<u8>,
    pub layout: Layout,
    /// The parts that are strings (`oculum_mesh::string`), once somebody asks.
    strings: std::cell::OnceCell<Vec<usize>>,
}
impl Pack {
    pub fn new(data: Vec<u8>, layout: Layout) -> Self {
        Self { data, layout, strings: Default::default() }
    }
    fn string(&self, part: usize) -> bool {
        let strings = self.strings.get_or_init(|| {
            let (vertices, indices) = (&self.data[self.layout.vertices.clone()], &self.data[self.layout.indices.clone()]);
            let is = |range: &Range<u32>| indices.get(range.start as usize * 4..range.end as usize * 4).is_some_and(|i| oculum_mesh::string(vertices, i).is_some());
            self.layout.draws.iter().filter(|d| is(&d.1)).map(|d| d.0).collect()
        });
        strings.contains(&part)
    }
}
/// Muscle, tendon and band, by their paint: `fibrous` of model.wgsl.
fn fibrous(word: u32) -> bool {
    matches!(word & PAINT, 0xd56855 | 0xe7d8c5)
}
/// Triangles of one part of a pack.
#[derive(Clone, Debug)]
pub struct Span {
    pub pack: usize,
    pub part: usize,
    pub indices: Range<u32>,
}

#[derive(Clone, Copy, Default)]
struct Point {
    x: f32,
    y: f32,
    z: f32,
    n: V3,
    /// Distance from the cut, positive where nothing is left.
    cut: f32,
    /// Share of tendon in a muscle.
    pale: f32,
}
#[derive(Clone, Copy)]
struct Texel {
    /// Towards the reader, in metres.
    z: f32,
    id: u32,
    n: [i8; 3],
    pale: u8,
}
const EMPTY: Texel = Texel { z: f32::NEG_INFINITY, id: 0, n: [0; 3], pale: 0 };
/// The normal of a cut face, which every other normal cannot have.
const FLAT: [i8; 3] = [0, 0, -127];

struct Camera {
    centre: V3,
    rows: [V3; 3],
    /// Pixels per metre.
    scale: f32,
    at: [f32; 2],
    female: f32,
    /// Axis and place of the cut.
    cut: Option<(V3, f32)>,
    /// The cut face looks at the reader.
    open: bool,
    flat: V3,
    grow: f32,
}
impl Camera {
    fn new(job: &Job) -> Self {
        let v = &job.view;
        let [w, h] = job.size.map(|s| s as f32);
        let ((s, c), (q, p)) = (v[4].sin_cos(), v[5].sin_cos());
        let rows = [[c, 0., -s], [-q * s, p, -q * c], [p * s, q, p * c]];
        let axis = v[8] as i32;
        let cut = (axis != 0).then(|| {
            let i = axis.unsigned_abs() as usize - 1;
            let n = if job.slope[2] > 0. { unit(job.slope) } else { std::array::from_fn(|k| if k == i { axis.signum() as f32 } else { 0. }) };
            (n, (v[7] - v[i]) * n[i])
        });
        let flat = cut.map_or([0., 0., 1.], |(n, _)| rows.map(|r| dot(r, n)));
        Self {
            centre: [v[0], v[1], v[2]],
            rows,
            scale: h / (2. * v[3].max(1e-6)),
            at: [w * (0.5 + 0.5 * v[12]) + job.shift[0], h * (0.5 - 0.5 * v[13]) + job.shift[1]],
            female: v[22],
            cut,
            open: flat[2] > 0.001,
            flat,
            grow: if axis == 0 { GROWTH / (h / (2. * v[3].max(1e-6))) } else { 0. },
        }
    }
    /// Where a pixel lies in the body.
    fn place(&self, [x, y]: [usize; 2], z: f32) -> V3 {
        let d = [(x as f32 + 0.5 - self.at[0]) / self.scale, (self.at[1] - y as f32 - 0.5) / self.scale, z];
        std::array::from_fn(|i| self.centre[i] + (0..3).map(|k| self.rows[k][i] * d[k]).sum::<f32>())
    }
    fn point(&self, bytes: &[u8], grow: bool) -> Point {
        let f = |i: usize| f32::from_le_bytes([bytes[i], bytes[i + 1], bytes[i + 2], bytes[i + 3]]);
        let s = |i: usize| f32::from(i16::from_le_bytes([bytes[i], bytes[i + 1]])) / 32767.;
        let (mut p, n) = ([f(0), f(4), f(8)], [s(12), s(14), s(16)]);
        if self.female > 0.001 {
            p = shape(p, self.female);
        }
        if grow {
            p = std::array::from_fn(|i| p[i] + n[i] * self.grow);
        }
        let d: V3 = std::array::from_fn(|i| p[i] - self.centre[i]);
        let [x, y, z] = self.rows.map(|r| dot(r, d));
        Point {
            x: self.at[0] + x * self.scale,
            y: self.at[1] - y * self.scale,
            z,
            n: self.rows.map(|r| dot(r, n)),
            cut: self.cut.map_or(-1., |(axis, at)| dot(d, axis) - at),
            pale: s(18),
        }
    }
}
/// The female figure: `atlas_shape` of the shader without the breathing.
fn shape([mut x, y, mut z]: V3, f: f32) -> V3 {
    let band = |a, b, c, d| smoothstep(a, b, y) * (1. - smoothstep(c, d, y));
    let (shoulder, hips) = (band(1.24, 1.36, 1.46, 1.56), band(0.72, 0.84, 0.90, 1.00));
    let (waist, chest) = (band(0.98, 1.06, 1.12, 1.20), band(1.18, 1.27, 1.34, 1.42));
    x *= 1. + f * (-0.075 * shoulder + 0.09 * hips - 0.055 * waist + 0.012 * chest);
    z *= 1. + f * (0.035 * hips - 0.02 * waist);
    let bust = (-(x * x) / 0.0056).exp() * (-(y - 1.255) * (y - 1.255) / 0.0032).exp();
    z += f * 0.018 * bust * smoothstep(0.015, 0.11, z);
    [x, y, z]
}

/// A picture that is being drawn.
pub struct Painter {
    pub job: Job,
    camera: Camera,
    spans: Vec<Span>,
    at: usize,
    row: usize,
    solid: Vec<Texel>,
    /// Context around what is shown: always behind it, and only its nearest layer.
    ghost: Vec<Texel>,
    points: Vec<Point>,
    pub rgba: Vec<u8>,
    total: usize,
}
/// Triangles, and rows of pixels, between two looks at the clock.
const TRIANGLES: usize = 2_500;
const ROWS: usize = 6;

impl Painter {
    pub fn new(job: Job, spans: Vec<Span>) -> Self {
        let n = job.size[0] * job.size[1];
        let ghosts = spans.iter().any(|s| job.colors[s.part] & GHOST != 0);
        Self {
            camera: Camera::new(&job),
            solid: vec![EMPTY; n],
            ghost: if ghosts { vec![EMPTY; n] } else { vec![] },
            total: spans.iter().map(|s| s.indices.len() / 3).sum(),
            points: vec![],
            rgba: vec![0; n * 4],
            job,
            spans,
            at: 0,
            row: 0,
        }
    }
    /// Triangles that were asked for.
    pub fn triangles(&self) -> usize {
        self.total
    }
    /// Works until `late` says stop or the picture is finished. Returns the finished share.
    pub fn step<'a>(&mut self, pack: impl Fn(usize) -> Option<&'a Pack>, mut late: impl FnMut() -> bool) -> f32 {
        while self.at < self.spans.len() {
            let span = &mut self.spans[self.at];
            let end = span.indices.end.min(span.indices.start.saturating_add(TRIANGLES as u32 * 3));
            let part = Span { indices: span.indices.start..end, ..*span };
            span.indices.start = end;
            if span.indices.is_empty() {
                self.at += 1;
            }
            if let Some(pack) = pack(part.pack) {
                self.draw(pack, &part);
            }
            if late() {
                return 0.8 * self.at as f32 / self.spans.len() as f32;
            }
        }
        let h = self.job.size[1];
        while self.row < h {
            let rows = self.row..(self.row + ROWS).min(h);
            self.row = rows.end;
            self.light(rows);
            if late() {
                break;
            }
        }
        if h == 0 { 1. } else { 0.8 + 0.2 * self.row as f32 / h as f32 }
    }
    fn draw(&mut self, pack: &Pack, span: &Span) {
        let word = self.job.colors[span.part];
        let stride = self.job.colors.len() / 2;
        let opacity = f32::from_bits(self.job.colors[stride + span.part]);
        if word == 0 {
            return;
        }
        let ghost = word & GHOST != 0;
        let grow = !ghost && (!fibrous(word) || pack.string(span.part));
        let (bytes, table) = (&pack.data[pack.layout.vertices.clone()], &pack.data[pack.layout.indices.clone()]);
        let Some(table) = table.get(span.indices.start as usize * 4..span.indices.end as usize * 4) else { return };
        let word_at = |b: &[u8]| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize;
        // The points of this piece lie close together in the file.
        let (mut low, mut high) = (usize::MAX, 0);
        for i in table.as_chunks::<4>().0 {
            (low, high) = (low.min(word_at(i)), high.max(word_at(i)));
        }
        if low > high || high >= bytes.len() / STRIDE {
            return;
        }
        self.points.clear();
        if high - low < table.len() {
            self.points.extend(bytes[low * STRIDE..(high + 1) * STRIDE].as_chunks::<STRIDE>().0.iter().map(|v| self.camera.point(v, grow)));
        }
        let direct = self.points.is_empty();
        let paint = Paint { id: span.part as u32, word, ghost, opacity };
        for t in table.as_chunks::<12>().0 {
            let corners = [0, 4, 8].map(|o| {
                let i = word_at(&t[o..]);
                if direct { self.camera.point(&bytes[i * STRIDE..][..STRIDE], grow) } else { self.points[i - low] }
            });
            self.triangle(corners, &paint);
        }
    }
    fn triangle(&mut self, [a, b, c]: [Point; 3], paint: &Paint) {
        let [w, h] = self.job.size;
        let (dx, dy, ex, ey) = (b.x - a.x, b.y - a.y, c.x - a.x, c.y - a.y);
        let det = dx * ey - dy * ex;
        if det.abs() < 1e-6 || a.cut.min(b.cut).min(c.cut) > 0. {
            return;
        }
        // Screens count downwards: a triangle that faces the reader turns the other way here.
        let front = det < 0.;
        let side = |v: f32, most: usize| (v.max(0.) as usize).min(most);
        let (x0, x1) = (side((a.x.min(b.x).min(c.x) - 0.5).ceil(), w), side((a.x.max(b.x).max(c.x) + 0.5).floor(), w));
        let (y0, y1) = (side((a.y.min(b.y).min(c.y) - 0.5).ceil(), h), side((a.y.max(b.y).max(c.y) + 0.5).floor(), h));
        let k = det.recip();
        let flat = !front && paint.word & SECTION != 0 && self.camera.open;
        // Around an open organ only the far side of the skin is drawn: the near one would veil all.
        let behind = paint.ghost && self.job.mood[3] > 0. && paint.word & PAINT == SHELL;
        let clips = self.camera.cut.is_some() && a.cut.max(b.cut).max(c.cut) > 0.;
        for y in y0..y1 {
            let py = y as f32 + 0.5 - a.y;
            // Where this row enters and leaves the triangle.
            let (u0, v0) = ((-(py * ex)) * k, (py * dx) * k);
            let (du, dv) = (ey * k, -dy * k);
            let (mut from, mut to) = (x0 as f32 + 0.5 - a.x, x1 as f32 + 0.5 - a.x);
            for (at, step) in [(u0, du), (v0, dv), (1. - u0 - v0, -du - dv)] {
                if step > 0. {
                    from = from.max(-at / step);
                } else if step < 0. {
                    to = to.min(-at / step);
                } else if at < 0. {
                    to = from;
                }
            }
            let start = ((from + a.x - 0.5).ceil().max(x0 as f32)) as usize;
            let end = ((to + a.x - 0.5).floor() + 1.).clamp(x0 as f32, x1 as f32) as usize;
            for x in start..end {
                let px = x as f32 + 0.5 - a.x;
                let (u, v) = (u0 + px * du, v0 + px * dv);
                let t = 1. - u - v;
                let of = |p: f32, q: f32, r: f32| p * t + q * u + r * v;
                if clips && of(a.cut, b.cut, c.cut) > 0. {
                    continue;
                }
                let z = of(a.z, b.z, c.z);
                let at = y * w + x;
                if paint.ghost {
                    if z > self.ghost[at].z && self.solid[at].id == 0 && (z <= 0. || !behind) {
                        self.ghost[at] = Texel { z, id: paint.id, n: normal([a.n, b.n, c.n], [t, u, v]), pale: 0 };
                    }
                    continue;
                }
                if z <= self.solid[at].z {
                    continue;
                }
                if paint.opacity < 1. {
                    let noise = (52.982 * (x as f32 * 0.06711 + y as f32 * 0.005838).fract()).fract();
                    if (noise + 0.25 * self.job.sample as f32).fract() >= paint.opacity {
                        continue;
                    }
                }
                let n = if flat { FLAT } else { normal([a.n, b.n, c.n], [t, u, v]) };
                let pale = (of(a.pale, b.pale, c.pale).clamp(0., 1.) * 255.) as u8;
                self.solid[at] = Texel { z, id: paint.id, n, pale };
            }
        }
    }
    /// Context, as the shader draws ghosts.
    fn veil(&self, texel: Texel) -> [f32; 4] {
        if texel.id == 0 {
            return [0.; 4];
        }
        let (n, paint) = (texel.n.map(|v| f32::from(v) / 127.), self.job.colors[texel.id as usize] & PAINT);
        let (tint, skin, organ) = (rgb(paint), paint == SHELL, self.job.mood[3]);
        let key = dot(n, [-0.48, 0.68, 0.56]).max(0.);
        let edge = 1. - n[2];
        let (color, alpha) = if organ > 0. {
            let warm = mix(tint, [0.78, 0.5, 0.4], if skin { 1. } else { 0.45 });
            let alpha = if skin { 0.05 + 0.3 * edge * edge * edge } else { 0.1 + 0.28 * edge * edge + 0.04 * key };
            (warm.map(|v| v * (0.5 + 0.55 * key)), alpha * organ)
        } else {
            let light = 0.46 + 0.42 * key + 0.12 * n[2];
            let alpha = if skin {
                0.105 + 0.40 * edge * edge + 0.038 * key
            } else {
                (0.16 + 0.17 * edge * edge) * if paint == BONE { self.job.view[15] } else { 1. }
            };
            (mix(tint, [0.79, 0.82, 0.85], if skin { 0.16 } else { 0.5 }).map(|v| v * light), alpha)
        };
        [color[0], color[1], color[2], alpha]
    }
    fn light(&mut self, rows: Range<usize>) {
        let [w, h] = self.job.size;
        let v = &self.job.view;
        let (organ, aspect) = (self.job.mood[3], v[6]);
        let floor = v[1] / v[3] - v[13];
        let metres = 1. / self.camera.scale;
        let lit = Lit::new(&self.job, &self.camera);
        for y in rows {
            for x in 0..w {
                let at = y * w + x;
                let uv = [(x as f32 + 0.5) / w as f32 * 2. - 1., (y as f32 + 0.5) / h as f32 * 2. - 1.];
                let r2 = uv[0] * uv[0] + uv[1] * uv[1];
                let texel = self.solid[at];
                let (color, alpha) = if texel.id == 0 {
                    // The shadow of the feet.
                    let shadow = [(uv[0] - v[12]) * aspect * v[3] / 0.32, (uv[1] - floor) * v[3] / 0.048];
                    let contact = 0.6 * (-(shadow[0] * shadow[0] + shadow[1] * shadow[1])).exp() * v[5].cos().max(0.) * (1. - organ);
                    let veil = self.ghost.get(at).map_or([0.; 4], |g| self.veil(*g));
                    if self.job.cutout && !self.job.veil {
                        ([veil[0], veil[1], veil[2]], 0.)
                    } else if self.job.veil {
                        let alpha = 1. - (1. - contact) * (1. - veil[3]);
                        ([0, 1, 2].map(|i| veil[i] * veil[3] / alpha.max(1e-6)), alpha)
                    } else {
                        let glow = (-1.32 * r2).exp();
                        let mut back = [0.043 + 0.092 * glow, 0.050 + 0.098 * glow, 0.058 + 0.101 * glow];
                        if organ > 0. {
                            let r = [uv[0] * aspect, uv[1]];
                            let fall = (-0.24 * (r[0] * r[0] + r[1] * r[1])).exp();
                            let mid = [0, 1, 2].map(|i| self.job.mood[i].max(0.).powf(1. / 2.2) * 0.72);
                            back = mix(back, mid.map(|m| m * (0.22 + 0.42 * fall)), organ);
                        }
                        let back = back.map(|b| b * (1. - contact));
                        (mix(back, [veil[0], veil[1], veil[2]], veil[3]), 1.)
                    }
                } else {
                    let open = self.crease(x, y, texel, metres);
                    let iris = self.job.irises.iter().find(|(id, _)| *id == texel.id as usize);
                    let color = match iris {
                        Some((_, frame)) => globe(self.camera.place([x, y], texel.z), *frame, texel.n.map(|v| f32::from(v) / 127.), open),
                        None => lit.color(texel, open),
                    };
                    (color, 1.)
                };
                let shade = (1. - self.job.vignette * r2).max(0.7);
                let color = legible(color.map(|v| v * shade), (uv[0] * 0.5 + 0.5, uv[1] * 0.5 + 0.5), self.job.contrast);
                let out = &mut self.rgba[at * 4..at * 4 + 4];
                for i in 0..3 {
                    out[i] = (color[i] * 255. + 0.5).clamp(0., 255.) as u8;
                }
                out[3] = (alpha * 255.) as u8;
            }
        }
    }
    /// How much light reaches a point between its neighbours: a few looks around it.
    fn crease(&self, x: usize, y: usize, here: Texel, metres: f32) -> f32 {
        if here.n == FLAT {
            return 1.;
        }
        let [w, h] = self.job.size;
        let reach = (0.012 / metres).clamp(2., 22.);
        // Turned from pixel to pixel, so that few looks do not make bands.
        let turn = (x * 7 + y * 13 + self.job.sample as usize * 5) % 8;
        let mut dark = 0.;
        for i in 0..6 {
            let (s, c) = SPIRAL[(turn + i * 5) % 16];
            let far = reach * (0.25 + 0.15 * i as f32);
            let (tx, ty) = (x as f32 + c * far, y as f32 + s * far);
            if tx < 0. || ty < 0. || tx >= w as f32 || ty >= h as f32 {
                continue;
            }
            let there = self.solid[ty as usize * w + tx as usize];
            if there.id == 0 {
                continue;
            }
            let d = [c * far * metres, -s * far * metres, there.z - here.z];
            let l = dot(d, d).sqrt().max(1e-6);
            let n = here.n.map(|v| f32::from(v) / 127.);
            dark += (dot(n, d) / l - 0.08).max(0.) * (1. - smoothstep(0.004, 0.05, l));
        }
        (-0.55 * dark).exp().max(0.3)
    }
    /// Which part is at each cell of a grid over the picture.
    pub fn ids(&self, [gw, gh]: [u32; 2]) -> Vec<u16> {
        let [w, h] = self.job.size;
        let mut out = Vec::with_capacity((gw * gh) as usize);
        for y in 0..gh as usize {
            for x in 0..gw as usize {
                let at = |v: usize, n: u32, size: usize| ((2 * v + 1) * size / (2 * n as usize)).min(size - 1);
                out.push(self.solid[at(y, gh, h) * w + at(x, gw, w)].id as u16);
            }
        }
        out
    }
}
/// The normal between three corners, towards the reader.
fn normal(n: [V3; 3], k: V3) -> [i8; 3] {
    let n: V3 = std::array::from_fn(|i| n[0][i] * k[0] + n[1][i] * k[1] + n[2][i] * k[2]);
    let s = 127. / dot(n, n).sqrt().max(1e-9) * if n[2] < 0. { -1. } else { 1. };
    n.map(|v| (v * s) as i8)
}
/// An iris under its cornea: `globe` of the shader with a simpler pattern.
fn globe(p: V3, frame: [f32; 4], n: V3, open: f32) -> V3 {
    let (x, y) = (2. * (p[0] - frame[0]) * frame[2], 2. * (p[1] - frame[1]) * frame[3]);
    let (r, turn) = ((x * x + y * y).sqrt(), y.atan2(x));
    let span = (r - 0.32) / 0.55;
    let rays = 0.5 * (turn * 61. + 3. * (turn * 7.).sin()).sin() + 0.3 * (turn * 97. + 2. * (span * 5.).sin()).sin();
    let ring = 1. - smoothstep(0.03, 0.11, (span - 0.38).abs());
    let pigment = (0.45 + 0.28 * rays + 0.12 * ring).clamp(0., 1.);
    let amber = mix([0.104, 0.046, 0.025], [0.73, 0.405, 0.159], pigment);
    let iris = amber.map(|v| v * (0.49 + 0.51 * smoothstep(0., 0.13, span)) * (1. - 0.79 * smoothstep(0.69, 0.865, r)));
    let eye = mix([0.014, 0.009, 0.012], iris, smoothstep(0.308, 0.33, r));
    let white = mix(eye, [0.755, 0.681, 0.625], smoothstep(0.851, 0.975, r));
    let shine = dot(n, unit([-0.27, 0.29, 1.])).clamp(0., 1.).powf(375.) + 0.62 * dot(n, unit([0.33, 0.23, 1.])).clamp(0., 1.).powf(1070.);
    let film = smoothstep(-0.27, 0.52, y);
    std::array::from_fn(|i| (white[i] * (0.87 - 0.29 * y) + [0.064, 0.083, 0.117][i] * film) * open + [0.95, 0.96, 1.][i] * shine)
}
/// Darkens bright parts under text: `atlas_contrast` of `legibility.wgsl`.
pub fn legible(rgb: V3, uv: (f32, f32), [w, h, from, to]: [f32; 4]) -> V3 {
    if w <= 0. {
        return rgb;
    }
    let (x, y) = (uv.0 * w, uv.1 * h);
    let margin = (w * 0.168).clamp(103., 260.);
    let header = if w < 760. {
        1. - smoothstep(64., 130., y)
    } else {
        let sides = 1. - smoothstep(320., 460., x) * (1. - smoothstep(w - 520., w - 400., x));
        let deep = 1. - smoothstep(64., (h * 0.33).clamp(105., 245.), y);
        (deep * sides).max(1. - smoothstep(40., 72., y))
    };
    let left = if from > 0. { 1. - smoothstep(from + 5., from + margin, x) } else { 0. };
    let right = if to < w { smoothstep(to - margin, to - 5., x) } else { 0. };
    let lower = if w < 760. {
        smoothstep(h - 165., h - 119., y)
    } else {
        (smoothstep(w - 352., w - 223., x) * smoothstep(h - 232., h - 119., y)).max(smoothstep(h - 80., h - 56., y))
    };
    let mask = 1. - (1. - left) * (1. - right) * (1. - header) * (1. - lower);
    if mask <= 0. {
        return rgb;
    }
    let l = rgb.map(|v| v.max(0.).powf(2.2));
    let gain = (1. + (l[0] * 0.2126 + l[1] * 0.7152 + l[2] * 0.0722) / 0.046).powf(-1. / 2.2);
    rgb.map(|v| v * (1. + (gain - 1.) * mask))
}
struct Paint {
    id: u32,
    word: u32,
    ghost: bool,
    opacity: f32,
}
/// Sixteen directions: sine and cosine.
const SPIRAL: [(f32, f32); 16] = {
    const A: f32 = 0.38268;
    const B: f32 = 0.92388;
    const C: f32 = std::f32::consts::FRAC_1_SQRT_2;
    [
        (0., 1.), (A, B), (C, C), (B, A), (1., 0.), (B, -A), (C, -C), (A, -B),
        (0., -1.), (-A, -B), (-C, -C), (-B, -A), (-1., 0.), (-B, A), (-C, C), (-A, B),
    ]
};

/// The studio lights on each kind of tissue: `studio` of the shader without its fine relief.
struct Lit<'a> {
    job: &'a Job,
    flat: V3,
    organ: f32,
}
struct Skin {
    base: V3,
    gloss: f32,
    sharp: f32,
    wrap: f32,
}
impl<'a> Lit<'a> {
    fn new(job: &'a Job, camera: &Camera) -> Self {
        Self { job, flat: camera.flat, organ: job.mood[3] }
    }
    fn skin(&self, word: u32, pale: f32) -> Skin {
        let paint = word & PAINT;
        let of = |base, gloss, sharp, wrap| Skin { base, gloss, sharp, wrap };
        let mut s = match paint {
            0xd56855 | 0xe7d8c5 => {
                let tendon = if paint == 0xe7d8c5 { 1. } else { smoothstep(0.09, 0.89, pale) };
                return of(mix([0.79, 0.296, 0.243], [0.948, 0.906, 0.836], tendon), 0.092 + 0.045 * tendon, 17. + 19. * tendon, 0.26);
            }
            BONE => return of([0.914, 0.897, 0.846], 0.042, 14., 0.12),
            0xb9cbd5 => of([0.80, 0.855, 0.873], 0.19, 58., 0.23),
            0xe54940 => of(mix([0.817, 0.139, 0.138], [0.78, 0.16, 0.11], self.organ), 0.235, 54., 0.34),
            0x659ee0 => of(mix([0.18, 0.337, 0.742], [0.24, 0.1, 0.25], self.organ), 0.235, 54., 0.34),
            0x983f38 | 0x954659 | 0xbc6853 => of(rgb(paint), 0.39, 86., 0.18),
            0xc26559 => of([0.46, 0.105, 0.088], 0.36, 74., 0.3),
            0xe8996e => of([0.939, 0.694, 0.59], 0.24, 60., 0.36),
            0xc3856a => of([0.865, 0.604, 0.503], 0.24, 60., 0.36),
            0xf2c85b | 0xf5cd67 => of([0.977, 0.818, 0.457], 0.096, 28., 0.32),
            0xd98b86 => of([0.745, 0.505, 0.486], 0.12, 30., 0.23),
            _ => of(rgb(paint), 0.155, 48., 0.23),
        };
        if self.organ > 0. && !matches!(paint, 0xc26559 | 0xe54940 | 0x659ee0) {
            let (deep, sheen) = match paint {
                0x983f38 => ([0.33, 0.095, 0.068], 0.3),
                0x954659 => ([0.3, 0.085, 0.13], 0.28),
                0xbc6853 => ([0.42, 0.13, 0.095], 0.3),
                0xe8996e => ([0.68, 0.35, 0.32], 0.26),
                0xc3856a => ([0.62, 0.30, 0.25], 0.26),
                0xd98b86 => ([0.72, 0.5, 0.5], 0.16),
                0xe5cdb2 => ([0.86, 0.76, 0.66], 0.2),
                0xf2b671 => ([0.84, 0.6, 0.42], 0.2),
                0xe9d3c4 => ([0.84, 0.72, 0.64], 0.42),
                0xb4554c => ([0.56, 0.2, 0.17], 0.34),
                0x6d3a52 => ([0.27, 0.11, 0.19], 0.34),
                0x93aa50 => ([0.3, 0.42, 0.16], 0.34),
                _ => (s.base.map(|v| v.powf(1.45) * 1.1), s.gloss * 1.15 + 0.04),
            };
            s.base = mix(s.base, deep, self.organ);
            s.gloss += (sheen - s.gloss) * self.organ;
            s.sharp += (30. - s.sharp) * self.organ;
        }
        s
    }
    fn color(&self, texel: Texel, open: f32) -> V3 {
        let id = texel.id as usize;
        let word = self.job.colors[id];
        let style = self.job.view[11];
        let mut edge = 0.;
        let mut color = if texel.n == FLAT {
            let base = if word & PAINT == BONE { [0.88, 0.75, 0.57] } else { rgb(word) };
            let base = if self.organ > 0. && word & PAINT != BONE { base.map(|v| v.powf(1.4)) } else { base };
            if style == 2. { [0.84, 0.88, 0.93] } else { base.map(|v| v * 0.95 * (0.84 + 0.19 * dot(self.flat, KEY).max(0.))) }
        } else {
            let n = texel.n.map(|v| f32::from(v) / 127.);
            edge = (1. - n[2]) * (1. - n[2]);
            if style == 2. {
                [0.86, 0.89, 0.93].map(|v| v * (0.22 + 0.78 * smoothstep(0., 0.82, n[2]) * open) * (0.82 + 0.18 * dot(n, KEY).max(0.)))
            } else {
                self.studio(n, edge, open, &self.skin(word, f32::from(texel.pale) / 255.))
            }
        };
        if self.job.dimmed.binary_search(&id).is_ok() && self.organ >= 0.99 {
            let grey = (color[0] + color[1] + color[2]) / 3.;
            color = mix(color, [grey; 3], 0.45).map(|v| v * 0.4);
        }
        if id == self.job.view[10] as usize {
            color = mix(color, [0.62, 0.82, 0.95], 0.34 + 0.22 * edge);
        }
        if id == self.job.view[9] as usize {
            color = [color[0] + 0.075 + 0.055 * edge, color[1] + 0.09 + 0.055 * edge, color[2] + 0.11 + 0.055 * edge];
        }
        color
    }
    fn studio(&self, n: V3, edge: f32, open: f32, s: &Skin) -> V3 {
        const FILL: V3 = [0.8300, 0.1532, 0.5363];
        const RIM: V3 = [0.6630, 0.5610, -0.4896];
        const HALF: V3 = [-0.2071, 0.3050, 0.9296];
        let o = self.organ;
        let diffuse = ((dot(n, KEY) + s.wrap) / (1. + s.wrap)).clamp(0., 1.);
        let fill = dot(n, FILL).max(0.);
        let broad = dot(n, HALF).clamp(0., 1.).powf(0.25 * s.sharp);
        let shine = s.gloss * (0.29 * broad + 0.71 * broad * broad * broad * broad) * (1. + 0.6 * o);
        let back = dot(n, RIM).max(0.) * (0.22 + 0.78 * edge);
        let k = |a: f32, b: f32| a + (b - a) * o;
        let ambient = [k(0.315, 0.17) + k(0.048, 0.03) * n[1], k(0.303, 0.15) + k(0.065, 0.03) * n[1], k(0.299, 0.145) + k(0.089, 0.04) * n[1]];
        let side = [k(0.208, 0.2), k(0.235, 0.16), k(0.277, 0.15)];
        let sun = [k(0.689, 0.98), k(0.661, 0.9), k(0.628, 0.84)];
        let rim = [k(0.23, 0.34), k(0.265, 0.17), k(0.32, 0.13)];
        let scatter = [0.26, 0.098, 0.062].map(|v: f32| v * s.wrap * (1. - diffuse));
        let seen = open.sqrt() * open;
        std::array::from_fn(|i| {
            let c = s.base[i] * (ambient[i] + side[i] * fill + scatter[i]) * open + (s.base[i] * sun[i] * diffuse + shine) * seen + rim[i] * back * open;
            let over = (c - 0.88).max(0.);
            c.min(0.88) + over / (1. + 8.333 * over)
        })
    }
}

/// Averages samples of one picture into `sum`. The first one starts it.
pub fn blend(sum: &mut Vec<u8>, new: &[u8], sample: u32) {
    if sample <= 1 || sum.len() != new.len() {
        sum.clear();
        sum.extend_from_slice(new);
        return;
    }
    let (old, all) = (sample - 1, sample);
    for (s, n) in sum.iter_mut().zip(new) {
        *s = ((u32::from(*s) * old + u32::from(*n) + all / 2) / all) as u8;
    }
}

#[cfg(test)]
mod tests;
