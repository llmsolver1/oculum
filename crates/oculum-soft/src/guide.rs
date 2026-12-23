//! Draws a moment of a guide (`oculum-scene`) on the CPU: skinned parts, saw cuts, fades, chips, the
//! shadow of the key light and the reflections of the studio. It follows `lit.wgsl` in outline.
mod math;
mod noise;
mod pose;
mod studio;
pub mod tissue;

pub use noise::Noise;
pub use pose::Moved;
pub use studio::Studio;

use math::*;
use oculum_scene::{Frame, Scene, Surface, V3, Vertex, math::v3, script::Camera};
use pose::Pose;
use tissue::{Point, look};

struct Eye {
    at: V3,
    right: V3,
    up: V3,
    back: V3,
    tan: [f32; 2],
}
impl Eye {
    fn new(c: &Camera, aspect: f32) -> Self {
        let back = (c.eye - c.target).unit();
        let right = c.up.cross(back).unit();
        let t = (c.fov.to_radians() * 0.5).tan();
        Eye {
            at: c.eye,
            right,
            up: back.cross(right),
            back,
            tan: [t * aspect, t],
        }
    }
}
/// Calls `each(index of the pixel, 1/depth, u, v)` for the pixels of a triangle. Corners: x, y, 1/depth.
#[inline]
fn fill([a, b, c]: [[f32; 3]; 3], [w, h]: [usize; 2], mut each: impl FnMut(usize, f32, f32, f32)) {
    let (dx, dy, ex, ey) = (b[0] - a[0], b[1] - a[1], c[0] - a[0], c[1] - a[1]);
    let det = dx * ey - dy * ex;
    let low = |i: usize| (a[i].min(b[i]).min(c[i]) - 0.5).ceil().max(0.) as usize;
    let high = |i: usize, most: usize| ((a[i].max(b[i]).max(c[i]) + 0.5).floor().max(0.) as usize).min(most);
    let (x0, x1, y0, y1) = (low(0), high(0, w), low(1), high(1, h));
    if x0 >= x1 || y0 >= y1 || det.abs() < 1e-7 {
        return;
    }
    let k = det.recip();
    let (du, dv) = (ey * k, -dy * k);
    for y in y0..y1 {
        let py = y as f32 + 0.5 - a[1];
        let (u0, v0) = (-(py * ex) * k, py * dx * k);
        let (mut from, mut to) = (x0 as f32 + 0.5 - a[0], x1 as f32 + 0.5 - a[0]);
        for (at, step) in [(u0, du), (v0, dv), (1. - u0 - v0, -du - dv)] {
            if step > 0. {
                from = from.max(-at / step)
            } else if step < 0. {
                to = to.min(-at / step)
            } else if at < 0. {
                to = from - 1.
            }
        }
        let start = (from + a[0] - 0.5).ceil().max(x0 as f32) as usize;
        let end = ((to + a[0] - 0.5).floor() + 1.).clamp(x0 as f32, x1 as f32) as usize;
        for x in start..end {
            let px = x as f32 + 0.5 - a[0];
            let (u, v) = (u0 + px * du, v0 + px * dv);
            each(y * w + x, a[2] + (b[2] - a[2]) * u + (c[2] - a[2]) * v, u, v);
        }
    }
}
struct Shadow {
    x: V3,
    y: V3,
    z: V3,
    mid: [f32; 2],
    half: f32,
    size: usize,
    depth: Vec<f32>,
}
impl Shadow {
    fn at(&self, p: V3) -> [f32; 3] {
        let k = self.size as f32 / (2. * self.half);
        [
            (p.dot(self.x) - self.mid[0] + self.half) * k,
            (p.dot(self.y) - self.mid[1] + self.half) * k,
            p.dot(self.z),
        ]
    }
    /// Share of the lamp that reaches the point: a few looks, turned from pixel to pixel.
    fn open(&self, p: V3, n: V3, ndl: f32, turn: f32) -> f32 {
        if ndl <= 0. {
            return 0.;
        }
        let texel = 2. * self.half / self.size as f32;
        let q = self.at(p + n * (texel * (1.2 + 1.8 * (1. - ndl))));
        let mut sum = 0.;
        for i in 0..6 {
            let (s, c) = (i as f32 * 2.399963 + turn * std::f32::consts::TAU).sin_cos();
            let r = ((i as f32 + 0.5) / 6.).sqrt() * (1.4 / texel).clamp(1.2, 5.);
            let (x, y) = (q[0] + c * r, q[1] + s * r);
            let clear = x < 0.
                || y < 0.
                || x >= self.size as f32
                || y >= self.size as f32
                || self.depth[y as usize * self.size + x as usize] <= q[2] + texel * 1.5 + r * texel * 0.6;
            sum += f32::from(u8::from(clear));
        }
        sum / 6.
    }
}

struct Corner {
    v: Vertex,
    m: Moved,
}
/// Tables that every picture needs. Made once.
pub struct Engine {
    pub noise: Noise,
    pub studio: Studio,
}
impl Engine {
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        Engine {
            noise: Noise::new(),
            studio: Studio::new(),
        }
    }
}

fn tone(c: C) -> C {
    let peak = c[0].max(c[1]).max(c[2]);
    if peak <= 1e-6 {
        return [0.; 3];
    }
    let x = peak * peak / (peak + 0.025);
    let y = if x > 0.52 {
        1. - 0.48 * (1. + (x - 0.52) / (0.48 * 1.15)).powf(-1.15)
    } else {
        x
    };
    let bleach = sat(1. - 1. / (1. + (peak - 0.72).max(0.) * 0.2));
    mix3(c.map(|v| v / peak), [1.; 3], bleach).map(|v| {
        let v = sat(v * y);
        if v <= 0.0031308 {
            v * 12.92
        } else {
            1.055 * v.powf(1. / 2.4) - 0.055
        }
    })
}
/// Computing time of each part of the work.
pub struct Times<'a> {
    clock: &'a dyn Fn() -> f64,
    last: f64,
    pub laps: Vec<(&'static str, f64)>,
}
impl<'a> Times<'a> {
    pub fn new(clock: &'a dyn Fn() -> f64) -> Self {
        Times {
            clock,
            last: clock(),
            laps: vec![],
        }
    }
    fn lap(&mut self, name: &'static str) {
        let now = (self.clock)();
        self.laps.push((name, now - self.last));
        self.last = now;
    }
    pub fn total(&self) -> f64 {
        self.laps.iter().map(|v| v.1).sum()
    }
}
/// Draws one frame. `rest`: the vertices of the scene, unpacked. `moved`: those of an earlier picture
/// of the same frame, when only the camera has turned. Glass is left out so far.
#[allow(clippy::too_many_arguments)]
pub fn picture(
    e: &Engine,
    scene: &Scene,
    rest: &[Vertex],
    frame: &Frame,
    camera: &Camera,
    size: [usize; 2],
    shift: [f32; 2],
    moved: Option<&[Moved]>,
    times: &mut Times,
) -> (Vec<u8>, Vec<Moved>) {
    let [w, h] = size;
    let aspect = w as f32 / h as f32;
    let eye = Eye::new(camera, aspect);
    let shown: Vec<usize> = (0..scene.parts.len()).filter(|&i| frame.opacity[i] > 0.004).collect();
    let moved = moved.map(<[Moved]>::to_vec).unwrap_or_else(|| {
        let pose = Pose::new(scene, &frame.joints);
        let mut out = vec![Moved::default(); rest.len()];
        for &i in &shown {
            let part = &scene.parts[i];
            let cut = frame.cuts.get(frame.cut[i] as usize);
            for k in part.first_vertex as usize..(part.first_vertex + part.vertices) as usize {
                let v = &rest[k];
                let mut p = v.pos;
                if let Some(c) = cut {
                    let d = c.normal.dot(p) - c.offset;
                    let facing = c.normal.dot(v.normal);
                    let side = if facing.abs() > 0.7 {
                        -facing.signum()
                    } else if d > 0. {
                        1.
                    } else {
                        -1.
                    };
                    if d.abs() < c.width * 0.5 && c.position > c.toward.dot(p) {
                        p = p + c.normal * (side * c.width * 0.5 - d);
                    }
                }
                let still = v.weights[0] > 0.999 && pose.still[v.joints[0] as usize];
                let a = if v.weights[0] > 0.999 {
                    frame.joints[v.joints[0] as usize]
                } else {
                    pose.of(v)
                };
                out[k] = if still {
                    Moved {
                        p: a.q.rotate(p) + a.p,
                        n: a.q.rotate(v.normal),
                        t: a.q.rotate(v.tangent),
                    }
                } else {
                    Moved {
                        p: a.apply(p),
                        n: a.normal(v.normal),
                        t: a.direction(v.tangent).unit(),
                    }
                };
            }
        }
        out
    });
    times.lap("pose");
    // Which triangle is at each pixel.
    let scale = [w as f32 * 0.5 / eye.tan[0], h as f32 * 0.5 / eye.tan[1]];
    let near = (camera.eye - camera.target).len() * 0.02;
    let mut depth = vec![0f32; w * h];
    let mut who = vec![u32::MAX; w * h];
    let mut screen: Vec<[f32; 3]> = vec![];
    let mut triangles = vec![];
    let mut table: Vec<usize> = vec![];
    for &i in &shown {
        let part = &scene.parts[i];
        screen.clear();
        screen.extend(moved[part.first_vertex as usize..][..part.vertices as usize].iter().map(|m| {
            let d = m.p - eye.at;
            let k = 1. / -d.dot(eye.back);
            [
                w as f32 * 0.5 + d.dot(eye.right) * k * scale[0] + shift[0],
                h as f32 * 0.5 - d.dot(eye.up) * k * scale[1] + shift[1],
                k,
            ]
        }));
        if frame.glass[i] > 0.5 {
            continue;
        }
        let base = table.len() as u32;
        table.push(i);
        let cut = frame.cuts.get(frame.cut[i] as usize);
        for t in scene.indices[part.first_index as usize..][..part.indices as usize]
            .as_chunks::<3>()
            .0
        {
            let c = t.map(|j| screen[j as usize]);
            if c.iter().any(|c| c[2] <= 0. || c[2] > 1. / near) {
                continue;
            }
            let id = triangles.len() as u32;
            let mut used = false;
            fill(c, size, |at, k, u, v| {
                if k <= depth[at] {
                    return;
                }
                if frame.opacity[i] < 0.996 {
                    let (x, y) = ((at % w) as f32, (at / w) as f32);
                    if (52.982_918 * (x * 0.067_110_56 + y * 0.005_837_15).fract()).fract() > frame.opacity[i] {
                        return;
                    }
                }
                if let Some(cut) = cut {
                    let p = |j: u32| rest[(part.first_vertex + j) as usize].pos;
                    let p = p(t[0]) * (1. - u - v) + p(t[1]) * u + p(t[2]) * v;
                    if (cut.normal.dot(p) - cut.offset).abs() < cut.width * 0.5 - 0.02 && cut.toward.dot(p) < cut.position {
                        return;
                    }
                }
                depth[at] = k;
                who[at] = id;
                used = true;
            });
            if used {
                triangles.push((base, t.map(|j| part.first_vertex + j), c));
            }
        }
    }
    times.lap("raster");
    // The lamp's view.
    let lamp = (eye.right * -0.60 + eye.up * 0.70 + eye.back * 0.68).unit();
    let x = V3::Y.cross(lamp).unit();
    let y = lamp.cross(x);
    let half = eye.tan[1] * (camera.eye - camera.target).len() * (1. + aspect * aspect).sqrt() * 1.15;
    let side = 1024;
    let mut shadow = Shadow {
        x,
        y,
        z: lamp,
        mid: [camera.target.dot(x), camera.target.dot(y)],
        half,
        size: side,
        depth: vec![f32::MIN; side * side],
    };
    for &i in &shown {
        let part = &scene.parts[i];
        if frame.opacity[i] < 0.5 || scene.materials[part.material as usize].surface == Surface::Overlay {
            continue;
        }
        screen.clear();
        screen.extend(
            moved[part.first_vertex as usize..][..part.vertices as usize]
                .iter()
                .map(|m| shadow.at(m.p)),
        );
        for t in scene.indices[part.first_index as usize..][..part.indices as usize]
            .as_chunks::<3>()
            .0
        {
            let map = &mut shadow.depth;
            fill(t.map(|j| screen[j as usize]), [side, side], |at, z, _, _| {
                if z > map[at] {
                    map[at] = z
                }
            });
        }
    }
    times.lap("shadow");
    let mut rgba = vec![255u8; w * h * 4];
    let mut hdr = vec![[0f32; 3]; w * h];
    let px_at_one = 1. / scale[1];
    for yy in 0..h {
        for xx in 0..w {
            let at = yy * w + xx;
            let uv = [(xx as f32 + 0.5) / w as f32, (yy as f32 + 0.5) / h as f32];
            let k = [aspect.min(1.), (1. / aspect).min(1.)];
            let id = who[at];
            if id == u32::MAX {
                let p = [(uv[0] - 0.5) * k[0] * 2., (uv[1] - 0.46) * k[1] * 2.];
                hdr[at] = mix3(
                    [0.040, 0.050, 0.064],
                    [0.0045, 0.0060, 0.0090],
                    step(0., 1.05, (p[0] * p[0] + p[1] * p[1]).sqrt()),
                );
                continue;
            }
            let (base, corners, s) = &triangles[id as usize];
            let index = table[*base as usize];
            let part = &scene.parts[index];
            // Where in the triangle, with perspective.
            let (dx, dy, ex, ey) = (s[1][0] - s[0][0], s[1][1] - s[0][1], s[2][0] - s[0][0], s[2][1] - s[0][1]);
            let det = 1. / (dx * ey - dy * ex);
            let (px, py) = (xx as f32 + 0.5 - s[0][0], yy as f32 + 0.5 - s[0][1]);
            let (u, v) = ((px * ey - py * ex) * det, (py * dx - px * dy) * det);
            let front = det < 0.;
            let q = [(1. - u - v) * s[0][2], u * s[1][2], v * s[2][2]];
            let sum = q[0] + q[1] + q[2];
            let q = q.map(|v| v / sum);
            let c = corners.map(|i| Corner {
                v: rest[i as usize],
                m: moved[i as usize],
            });
            let of = |f: fn(&Corner) -> f32| f(&c[0]) * q[0] + f(&c[1]) * q[1] + f(&c[2]) * q[2];
            let of3 = |f: fn(&Corner) -> V3| f(&c[0]) * q[0] + f(&c[1]) * q[1] + f(&c[2]) * q[2];
            let world = of3(|c| c.m.p);
            let view = (eye.at - world).unit();
            let face = if front { 1. } else { -1. };
            let n0 = of3(|c| c.m.n).unit() * face;
            let tangent = of3(|c| c.m.t);
            let t0 = (tangent - n0 * n0.dot(tangent)).unit_or(eye.right);
            let b0 = n0.cross(t0);
            let rn = of3(|c| c.v.normal).unit() * face;
            let rt = of3(|c| c.v.tangent);
            let rt = (rt - rn * rn.dot(rt)).unit_or(V3::X);
            let rb = rn.cross(rt);
            let m = &scene.materials[part.material as usize];
            let ndv0 = n0.dot(view).abs().max(0.05);
            let r = Point {
                p: of3(|c| c.v.pos),
                n: rn,
                t: rt,
                b: rb,
                home: (part.min + part.max) * 0.5,
                px: px_at_one / depth[at] / ndv0.max(0.3).sqrt(),
                open: sat(of(|c| c.v.open)),
                thick: sat(of(|c| c.v.thick)) * 20.,
                wear: sat(of(|c| c.v.wear)),
                flow: frame.flow[index],
                slant: ndv0,
            };
            let mut l = look(&e.noise, &r, m);
            if !front {
                l.albedo = mul(m.accent, 0.6);
                l.metal = 0.;
                l.slope = V3::ZERO;
            }
            if l.glow {
                hdr[at] = l.albedo;
                continue;
            }
            let tip = |k: f32| {
                let n = (n0 - t0 * (l.slope.dot(r.t) * k) - b0 * (l.slope.dot(r.b) * k)).unit();
                let d = n.dot(view);
                if d < 0.06 { (n + view * (0.06 - d)).unit() } else { n }
            };
            let (n, nc) = (tip(1.), tip(l.film));
            let turn = (52.982_918 * (xx as f32 * 0.067_110_56 + yy as f32 * 0.005_837_15).fract()).fract();
            let ndl = n.dot(lamp);
            let sun = shadow.open(world, n0, n0.dot(lamp), turn);
            // Creases between parts, from the depths around.
            let mut dark = 0.;
            let here = 1. / depth[at];
            let reach = (half * 0.10).clamp(1.5, 30.);
            let far = reach / (here * px_at_one);
            for i in 0..5 {
                let (s, c) = (
                    (i as f32 * 2.4 + turn * std::f32::consts::TAU).sin(),
                    (i as f32 * 2.4 + turn * std::f32::consts::TAU).cos(),
                );
                let g = far * (0.15 + 0.17 * i as f32);
                let (x, y) = (xx as f32 + c * g, yy as f32 + s * g);
                if x < 0. || y < 0. || x >= w as f32 || y >= h as f32 {
                    continue;
                }
                let o = y as usize * w + x as usize;
                if who[o] == u32::MAX {
                    continue;
                }
                let mm = here * px_at_one;
                let d = eye.right * (c * g * mm) - eye.up * (s * g * mm) + eye.back * (here - 1. / depth[o]);
                let len = d.len().max(1e-3);
                dark += (n0.dot(d) / len - 0.1).max(0.) * (1. - step(reach * 0.5, reach * 1.6, len));
            }
            let near = (-0.55 * dark).exp();
            let ao = r.open.min(near) * mix(1., r.open.max(near), 0.5) * l.cavity;
            let key = [1.30, 1.215, 1.09];
            let base = mul(l.albedo, 1. - l.metal);
            let f0 = mix3([0.04; 3], l.albedo, l.metal);
            let to_studio = |d: V3| v3(d.dot(eye.right), d.dot(eye.up), d.dot(eye.back));
            let glow = e.studio.glow(to_studio(n));
            let warmth = mix3([1.; 3], [1.13, 0.98, 0.86], sat((l.scatter[0] - l.scatter[2]) * 0.6));
            let deep = l.scatter.iter().any(|&v| v > 0.);
            let received: C = std::array::from_fn(|i| {
                let radius = l.scatter[i].max(1e-3);
                let wrap = (0.06 + radius * 0.09).min(0.32) * sat(radius * 4.);
                let wide = sat((ndl + wrap) / (1. + wrap)).powf(1. + wrap);
                let mut direct = wide * mix(sun, sun.sqrt(), wrap) * l.cavity;
                if deep {
                    direct += (-r.thick.min(20.) / (radius * 2.4)).exp() * sat(0.35 - n0.dot(lamp) * 0.9) * 0.55;
                }
                let (a, b, c) = (
                    2.0404 * base[i] - 0.3324,
                    -4.7951 * base[i] + 0.6417,
                    2.7552 * base[i] + 0.6903,
                );
                direct * key[i] + glow[i] * ao.max(((ao * a + b) * ao + c) * ao) * warmth[i]
            });
            let shine = |n: V3, rough: f32, f0: C, edge: f32| -> C {
                let ndv = n.dot(view).clamp(0.02, 1.);
                let mirror = n * (2. * n.dot(view)) - view;
                let below = sat(1. + mirror.dot(n0) * 1.6);
                let open = sat((ndv + ao).powf(2f32.powf(-16. * rough - 1.)) - 1. + ao) * below * below;
                let mut sky = e.studio.mirror(to_studio(mirror), rough);
                if l.calm {
                    let k = step(1.6, 6.5, luma(sky));
                    sky = mul(sky, k);
                }
                let around = [
                    0.30 * (glow[0] * 0.8 + 0.13),
                    0.085 * (glow[1] * 0.8 + 0.12),
                    0.06 * (glow[2] * 0.8 + 0.11),
                ];
                let sky = mix3(around, sky, open);
                // The key lamp.
                let hv = (view + lamp).unit();
                let a = (rough * rough + 0.05).min(1.);
                let ndh = sat(n.dot(hv));
                let d = (ndh * a * a - ndh) * ndh + 1.;
                let fresnel = (1. - sat(view.dot(hv))).powi(5);
                let l0 = sat(n.dot(lamp));
                let ggx = a * a / (std::f32::consts::PI * d * d) * (rough * rough / a).powi(2).max(0.05) * 0.5
                    / mix(2. * l0 * ndv, l0 + ndv, a).max(1e-3)
                    * l0
                    * std::f32::consts::PI
                    * sun;
                let ra = [
                    1. - rough,
                    0.0425 - 0.0275 * rough,
                    1.04 - 0.572 * rough,
                    0.022 * rough - 0.04,
                ];
                let q = (ra[0] * ra[0]).min(2f32.powf(-9.28 * ndv)) * ra[0] + ra[1];
                let (sa, sb) = (-1.04 * q + ra[2], 1.04 * q + ra[3]);
                std::array::from_fn(|i| {
                    sky[i] * (f0[i] * sa + edge * sb) + (f0[i] + (edge - f0[i]).max(0.) * fresnel) * ggx * key[i]
                })
            };
            let spec = shine(n, l.rough, f0, 1.);
            let ndv = n.dot(view).clamp(0.02, 1.);
            let mut color: C = std::array::from_fn(|i| {
                base[i] * received[i] * (1. - f0[i] * 0.5)
                    + l.sheen[i] * (1. - ndv).powi(3) * (glow[i] * ao + key[i] * ndl.max(0.) * sun * 0.5)
            });
            let mut gloss = spec;
            if l.wet > 0. {
                let flat = if l.calm {
                    0.30
                } else if l.film > 0.95 {
                    0.9
                } else {
                    0.45
                };
                let film = shine(nc, mix(0.30, 0.085, l.wet), [0.04; 3], flat);
                let fresnel = (0.04 + flat * (1. - nc.dot(view).clamp(0.02, 1.)).powi(5)) * l.wet;
                color = mul(color, 1. - fresnel);
                gloss = std::array::from_fn(|i| spec[i] * (1. - fresnel) + film[i] * l.wet * 1.25);
            }
            hdr[at] = std::array::from_fn(|i| (color[i] + gloss[i]).min(14.));
        }
    }
    times.lap("light");
    // Chips in the air, as small dots.
    for m in &frame.motes {
        let d = m.at - eye.at;
        let k = 1. / -d.dot(eye.back);
        let (x, y) = (
            w as f32 * 0.5 + d.dot(eye.right) * k * scale[0],
            h as f32 * 0.5 - d.dot(eye.up) * k * scale[1],
        );
        let r = (m.size * k * scale[1]).max(0.6);
        for yy in (y - r).max(0.) as usize..((y + r).max(0.) as usize + 1).min(h) {
            for xx in (x - r).max(0.) as usize..((x + r).max(0.) as usize + 1).min(w) {
                let at = yy * w + xx;
                if (xx as f32 + 0.5 - x).hypot(yy as f32 + 0.5 - y) <= r && k > depth[at] {
                    hdr[at] = [0.75, 0.62, 0.45];
                }
            }
        }
    }
    for (at, c) in hdr.iter().enumerate() {
        let uv = [(at % w) as f32 / w as f32 - 0.5, (at / w) as f32 / h as f32 - 0.5];
        let p = [uv[0] * aspect.min(1.), uv[1] * (1. / aspect).min(1.)];
        let v = 1. - 0.3 * step(0.1, 0.95, (p[0] * p[0] + p[1] * p[1]) * 2.6);
        for (i, v) in tone(mul(*c, v)).into_iter().enumerate() {
            rgba[at * 4 + i] = (v * 255. + 0.5) as u8;
        }
    }
    times.lap("tone");
    (rgba, moved)
}
