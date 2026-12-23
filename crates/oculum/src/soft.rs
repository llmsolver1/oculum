//! The three pictures that the page's own shaders draw, computed on the CPU. The interface is
//! drawn there when the browser has no GPU, or only one that is simulated in software (see
//! `web::cpu_interface`), and then no shader runs on the page. All 3D views come from workers and
//! are not affected.
//!
//! Each function here is the shader of the same name line by line: `vision.wgsl`,
//! `simulation.wgsl`, `body/zoom/photo.wgsl` with `body/legibility.wgsl`. Change both together.
use crate::state::AppState;
use rune::{Cx, El, Pixels, el};
use std::{
    cell::RefCell,
    hash::{DefaultHasher, Hash, Hasher},
};

type V2 = [f32; 2];
type Rgb = [f32; 3];

/// Shader pictures are drawn here instead of on the GPU.
pub fn on() -> bool {
    #[cfg(target_arch = "wasm32")]
    return crate::web::cpu_interface();
    #[cfg(not(target_arch = "wasm32"))]
    false
}

/// Which picture. Each keeps its last one.
#[derive(Clone, Copy)]
pub enum Slot {
    Vision,
    Simulation,
    Photo,
}
struct Drawn {
    of: u64,
    /// When it last changed, in Unix milliseconds.
    at: i64,
    sharp: bool,
    image: Pixels,
}
thread_local! {
    static DRAWN: RefCell<[Option<Drawn>; 3]> = const { RefCell::new([None, None, None]) };
}
/// Pixels of a picture that changes with every frame.
const QUICK: f32 = 90_000.;
/// It counts as changing for this long after a change, in ms.
const MOVING: i64 = 160;

/// An element of `w` by `h` points with a picture: `make` gives its colours at points in 0..1, and
/// `of` names everything they depend on. While that keeps changing, the picture is a small one.
pub fn layer<D: Fn(V2) -> Rgb>(cx: &Cx<AppState>, slot: Slot, of: impl Hash, [w, h]: V2, most: f32, make: impl FnOnce() -> D) -> El {
    let mut hash = DefaultHasher::new();
    (of, w.to_bits(), h.to_bits()).hash(&mut hash);
    let (of, now, scale) = (hash.finish(), cx.unix_ms(), cx.env().scale.clamp(1., 2.));
    let image = DRAWN.with_borrow_mut(|drawn| {
        let old = &mut drawn[slot as usize];
        let (changed, since) = old.as_ref().map_or((true, i64::MAX), |d| (d.of != of, now - d.at));
        let sharp = if changed { since > MOVING } else { true };
        if changed || (since > MOVING && old.as_ref().is_some_and(|d| !d.sharp)) {
            let pixels = (w * h * scale * scale).min(if sharp { most } else { QUICK });
            let k = (pixels / (w * h).max(1.)).sqrt();
            let [cols, rows] = [w, h].map(|v| (v * k).round().max(1.) as u32);
            let at = if changed { now } else { old.as_ref().map_or(now, |d| d.at) };
            *old = Some(Drawn { of, at, sharp, image: Pixels::from_rgba(cols, rows, paint([cols, rows], make())) });
        }
        let d = old.as_ref().expect("drawn above");
        if !d.sharp {
            cx.wake_at_unix(d.at + MOVING + 1);
        }
        d.image.clone()
    });
    el().absolute(0., 0.).size(w, h).pixels(&image)
}
fn paint([w, h]: [u32; 2], draw: impl Fn(V2) -> Rgb) -> Vec<u8> {
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let c = draw([(x as f32 + 0.5) / w as f32, (y as f32 + 0.5) / h as f32]);
            out.extend(c.map(|v| (v.clamp(0., 1.) * 255. + 0.5) as u8));
            out.push(255);
        }
    }
    out
}

/// A picture to read from, smoothly between its pixels.
pub struct Texture {
    size: [usize; 2],
    rgba: Vec<u8>,
}
impl Texture {
    pub fn new(image: &Pixels) -> Self {
        let (w, h) = image.size();
        let rgba = image.rgba();
        if w == 0 || h == 0 || rgba.len() != (w * h * 4) as usize {
            return Self { size: [1, 1], rgba: vec![0, 0, 0, 255] };
        }
        Self { size: [w as usize, h as usize], rgba }
    }
    fn at(&self, uv: V2) -> [f32; 4] {
        let [w, h] = self.size;
        let x = (uv[0] * w as f32 - 0.5).clamp(0., (w - 1) as f32);
        let y = (uv[1] * h as f32 - 0.5).clamp(0., (h - 1) as f32);
        let (x0, y0) = (x as usize, y as usize);
        let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
        let (fx, fy) = (x - x0 as f32, y - y0 as f32);
        let texel = |x: usize, y: usize| &self.rgba[(y * w + x) * 4..][..4];
        let (a, b, c, d) = (texel(x0, y0), texel(x1, y0), texel(x0, y1), texel(x1, y1));
        std::array::from_fn(|i| {
            let top = f32::from(a[i]) * (1. - fx) + f32::from(b[i]) * fx;
            let low = f32::from(c[i]) * (1. - fx) + f32::from(d[i]) * fx;
            (top * (1. - fy) + low * fy) / 255.
        })
    }
    fn rgb(&self, uv: V2) -> Rgb {
        let [r, g, b, _] = self.at(uv);
        [r, g, b]
    }
}

fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}
fn mix(a: Rgb, b: Rgb, k: f32) -> Rgb {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * k)
}
fn times(a: Rgb, k: f32) -> Rgb {
    a.map(|v| v * k)
}
fn plus(a: Rgb, b: Rgb, k: f32) -> Rgb {
    std::array::from_fn(|i| a[i] + b[i] * k)
}
/// WGSL's `fract`: never negative.
fn fract(v: f32) -> f32 {
    v - v.floor()
}
fn inside(uv: V2) -> V2 {
    uv.map(|v| v.clamp(0.002, 0.998))
}

/// What a person sees: `vision.wgsl`.
pub fn vision(picture: Texture, field: Texture, fov: f32, half_width: f32, around: Rgb) -> impl Fn(V2) -> Rgb {
    move |uv| {
        let [r, g, b, seen] = field.at(uv.map(|v| v.clamp(0.001, 0.999)));
        let (glow, distort) = (g * 3., b);
        let mut deg = uv.map(|v| (v - 0.5) * 2. * fov);
        if distort > 0. {
            let [x, y] = deg;
            deg = [
                x + 0.21 * distort * (y * 0.8 + distort * 4.).sin(),
                y + 0.21 * distort * (x * 0.67 + distort * 5.).cos(),
            ];
        }
        let at = deg.map(|v| v / (2. * half_width) + 0.5);
        let outside = at.map(|v| (-v).max(v - 1.)).into_iter().fold(f32::MIN, f32::max) * half_width;
        let rgb = times(mix(picture.rgb(inside(at)), around, smoothstep(0., 0.3, outside)), r);
        let rgb = times(plus(rgb, [1., 0.83, 0.48], glow.min(1.7) * 0.95), seen);
        let edge = (uv[0] * 2. - 1.).hypot(uv[1] * 2. - 1.);
        times(rgb, 1. - 0.2 * smoothstep(0.72, 1.42, edge))
    }
}

/// A photograph with a marker: `photo.wgsl`. `values` are the shader's twelve.
pub fn photo(picture: Texture, values: [f32; 12]) -> impl Fn(V2) -> Rgb {
    let [a, b, c, d, w, h, left, top, side, mark_x, mark_y, radius] = values;
    move |at| {
        let uv = [(at[0] * w - left) / side, (at[1] * h - top) / side];
        let r2 = (uv[0] - 0.5).powi(2) + (uv[1] - 0.5).powi(2);
        let rgb = if uv.iter().all(|v| (0. ..=1.).contains(v)) {
            let mut rgb = picture.rgb(uv);
            if radius > 0. {
                let far = ((uv[0] - mark_x).hypot(uv[1] - mark_y) - radius).abs() * side;
                rgb = mix(rgb, [0.046, 0.021, 0.014], 1. - smoothstep(1.5, 2.7, far));
                rgb = mix(rgb, [1., 0.906, 0.694], 1. - smoothstep(0.5, 1.3, far));
            }
            rgb
        } else {
            plus([0.054, 0.041, 0.052], [0.115, 0.055, 0.033], (-3.1 * r2).exp())
        };
        contrast(rgb, at, [a, b, c, d])
    }
}
/// Darkens bright parts under text: `atlas_contrast` in `legibility.wgsl`.
fn contrast(rgb: Rgb, uv: V2, [w, h, from, to]: [f32; 4]) -> Rgb {
    if w <= 0. {
        return rgb;
    }
    let (x, y) = (uv[0] * w, uv[1] * h);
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
        let controls = smoothstep(w - 352., w - 223., x) * smoothstep(h - 232., h - 119., y);
        controls.max(smoothstep(h - 80., h - 56., y))
    };
    let mask = 1. - (1. - left) * (1. - right) * (1. - header) * (1. - lower);
    if mask <= 0. {
        return rgb;
    }
    let linear = rgb.map(|v| v.max(0.).powf(2.2));
    let light = linear[0] * 0.2126 + linear[1] * 0.7152 + linear[2] * 0.0722;
    let gain = (1. + light / 0.046).powf(-1. / 2.2);
    times(rgb, 1. + (gain - 1.) * mask)
}

/// Vessel, cortex and field effects of a case film: `simulation.wgsl`. `values` are the
/// shader's five: aspect, progress, mechanism, chapter, marker.
pub fn simulation(night: Texture, [aspect, t, mechanism, chapter, marker]: [f32; 5]) -> impl Fn(V2) -> Rgb {
    let k = mechanism as i32;
    move |uv| {
        if chapter >= 2. {
            perceived(&night, uv, aspect, t, k)
        } else if k == 6 {
            cortex(uv, marker)
        } else {
            vessel(uv, t, k, marker)
        }
    }
}
/// Integral of smoothstep: flow that slows and recovers never runs backwards.
fn ramp(a: f32, b: f32, t: f32) -> f32 {
    let u = ((t - a) / (b - a)).clamp(0., 1.);
    (b - a) * u * u * u * (1. - 0.5 * u) + (t - b).max(0.)
}
fn cortex([x, y]: V2, marker: f32) -> Rgb {
    let wave = x - marker;
    let mut c = [0.12, 0.08, 0.10];
    for i in 0..6 {
        let a = i as f32;
        let line = 0.22 + 0.106 * a + 0.038 * (12. * x + a * 0.32).sin();
        let net = (y - line - 0.02 * (x * 56. + a).sin()).abs();
        let node = (fract(x * 12. + a * 0.29) - 0.5).hypot((y - line) * 22.);
        c = plus(c, [0.34, 0.20, 0.19], (-net * 75.).exp() + (-node * 3.4).exp());
    }
    c = times(c, 1. - 0.72 * smoothstep(-0.4, -0.15, wave) * (1. - smoothstep(-0.06, 0., wave)));
    plus(c, [1., 0.7, 0.18], (-(wave + 0.02 * (y * 17.).sin()).abs() * 29.).exp())
}
fn vessel([x, v]: V2, t: f32, k: i32, marker: f32) -> Rgb {
    let y = (v - 0.5) * 2.;
    let spasm = smoothstep(0.10, 0.5, t) * (1. - smoothstep(0.68, 1., t));
    let local = (-((x - 0.5).abs() * 6.5).powi(2)).exp();
    let constriction = match k {
        1 => spasm * 0.76,
        5 => smoothstep(0.12, 0.92, t) * 0.82,
        _ => 0.,
    };
    let lumen = 0.36 * (1. - constriction * local) * (1. + 0.028 * (44. * t - 4. * x).sin());
    let outer = 0.53 + 0.01 * (32. * x + 4. * y).sin();
    let d = y.abs();
    let fibres = 0.5 + 0.5 * (148. * d + 3. * (34. * x + 6. * d).sin()).sin();
    let mut c = plus([0.047, 0.057, 0.076], [0.12, 0.035, 0.028], (-d * d * 2.).exp());
    let wall = mix([0.36, 0.095, 0.09], [0.94, 0.51, 0.36], 0.38 + 0.18 * fibres + 0.23 * (d * 22.).sin());
    c = mix(c, wall, 1. - smoothstep(outer - 0.008, outer, d));
    c = plus(c, [0.43, 0.19, 0.14], (-(d - lumen).abs() * 64.).exp());
    if k == 5 && d > lumen && d < outer {
        let nucleus = (fract(27. * x + (y * 14.).sin()) - 0.5).hypot(fract(y * 9.) - 0.5);
        c = mix(c, [0.74, 0.52, 0.94], local * constriction * (1. - smoothstep(0.14, 0.22, nucleus)));
    }
    if d >= lumen {
        return c;
    }
    let embolic = k == 0 || k == 4;
    let mut block = if embolic { smoothstep(0.31, 0.44, t) } else { constriction };
    let mut speed = t - ramp(0.31, 0.44, t);
    match k {
        1 => speed = t - 0.86 * (ramp(0.10, 0.5, t) - ramp(0.68, 1., t)),
        5 => speed = t - 0.92 * ramp(0.12, 0.92, t),
        3 => {
            block = 0.82 * smoothstep(0.1, 0.7, t);
            speed = t - 0.94 * ramp(0.1, 0.7, t);
        }
        _ => {}
    }
    let downstream = if k == 3 { 1. } else { smoothstep(0.48, 0.59, x) };
    c = times([0.25, 0.016, 0.027], (1. - 0.55 * block * downstream) * (1. - 0.7 * d / lumen));
    // Flattened biconcave red cells passing the stenosis.
    for i in 0..if k == 3 { 1 } else { 5 } {
        let a = i as f32;
        let at = fract(x * 5. - speed * (5. + 0.3 * a) + 0.4 * a + 0.17 * (a * 7.).sin()) - 0.5;
        let q = if k == 3 {
            [at * 2.7, y / lumen * 1.25]
        } else {
            [at * 4.3, (y / lumen - 0.35 * (a - 2.) - 0.07 * (8. * x + a).sin()) * 5.]
        };
        let r = q[0].hypot(q[1]);
        let light = 0.63 + 0.40 * (-((r - 0.64).abs() * 5.).powi(2)).exp() - 0.22 * q[1];
        let share = (1. - smoothstep(0.82, 1., r)) * (1. - block * downstream) * smoothstep(0.05, 0.22, lumen);
        c = mix(c, times([0.85, 0.105, 0.08], light), share);
    }
    if embolic {
        let q = [(x - marker) * 15., y * 2.85];
        let r = q[0].hypot(q[1]) + 0.035 * (q[0] * 16.).sin() * (q[1] * 13.).sin();
        let light = 0.82 + 0.08 * (q[1] * 29. + (q[0] * 12.).sin()).sin() - 0.32 * r - 0.19 * q[1];
        c = mix(c, times([1., 0.78, 0.41], light), 1. - smoothstep(0.96, 1.02, r));
    }
    c
}
fn perceived(night: &Texture, uv: V2, aspect: f32, t: f32, k: i32) -> Rgb {
    let right = uv[0] >= 0.5;
    let span = (0.48 * aspect).min(0.94);
    let [x, y] = [(uv[0] - if right { 0.75 } else { 0.25 }) * aspect / span, (uv[1] - 0.5) / span];
    let mut c = night.rgb(inside([x + 0.5, y + 0.5]));
    let loss = smoothstep(0.05, 0.22, t);
    let r = x.hypot(y);
    if k == 4 || k == 5 {
        c = times(c, 1. - 0.93 * loss * smoothstep(-0.006, 0.006, x));
    } else if k == 6 {
        let a = y.atan2(x + 0.00001);
        let front = 0.03 * (3.35 * t).exp();
        let zone = smoothstep(0., 0.025, x);
        let band = (r - front - 0.014 * (a * 42.).sin()).abs();
        let dark = smoothstep(front * 0.35, front * 0.55, r) * (1. - smoothstep(front - 0.02, front, r));
        c = times(c, 1. - zone * 0.65 * dark * (1. - smoothstep(0.8, 0.94, t)));
        c = plus(c, [1., 0.87, 0.48], zone * (-band * 104.).exp() * (0.78 + 0.22 * (t * 34.).sin()));
    } else if right {
        let outer = k == 2;
        let (at, shape) = if outer { ([0.26, 0.025], 0.76) } else { ([0.134, -0.06], 1.4) };
        let r = (x - at[0]).hypot((y - at[1]) * shape);
        let radius = if k == 3 { 0.044 } else { 0.105 };
        let share = if k < 2 { loss * (1. - smoothstep(0.62, 0.96, t)) } else { loss };
        c = times(c, 1. - 0.89 * share * (1. - smoothstep(radius * 0.6, radius, r)));
        if k == 1 || outer {
            let ring = (-(r - radius).abs() * 140.).exp() * (0.62 + 0.26 * (t * 37.).sin());
            c = plus(c, [1., 0.85, 0.43], share * (1. - smoothstep(0.32, 0.8, t)) * ring);
        }
    }
    if r < 0.009 {
        c = [0.99, 0.82, 0.4];
    }
    mix(c, [0.04, 0.05, 0.07], smoothstep(0.48, 0.5, x.abs().max(y.abs())))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain(rgba: [u8; 4]) -> Texture {
        Texture { size: [2, 2], rgba: rgba.repeat(4) }
    }
    fn close(a: Rgb, b: Rgb) -> bool {
        a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.01)
    }

    #[test]
    fn a_scotoma_is_dark_and_the_healthy_field_shows_the_picture() {
        let picture = || plain([200, 100, 50, 255]);
        let at = |field: [u8; 4]| vision(picture(), plain(field), 10., 15., [0.4; 3])([0.5, 0.5]);
        assert!(close(at([255, 0, 0, 255]), [200. / 255., 100. / 255., 50. / 255.]));
        assert!(close(at([0, 0, 0, 255]), [0.; 3]), "scotoma");
        assert!(close(at([255, 0, 0, 0]), [0.; 3]), "outside the field");
        assert!(at([0, 255, 0, 255])[0] > 0.9, "aura glows");
        // Beyond the picture its surroundings show.
        assert!(close(vision(picture(), plain([255, 0, 0, 255]), 60., 15., [0.4; 3])([0.05, 0.5]), times([0.4; 3], 1. - 0.2 * smoothstep(0.72, 1.42, 0.9))));
    }
    #[test]
    fn a_photograph_keeps_its_colours_apart_from_text_margins() {
        let show = photo(plain([230, 230, 230, 255]), [1200., 800., 300., 900., 1200., 800., 200., 0., 800., 0.5, 0.5, 0.1]);
        assert!(close(show([0.5, 0.5]), [230. / 255.; 3]), "middle");
        assert!(show([0.26, 0.4])[0] < 0.6, "under the rail");
        assert!(close(show([(200. + 480.) / 1200., 0.5]), [1., 0.906, 0.694]), "marker");
    }
    #[test]
    fn every_film_chapter_has_finite_colours() {
        for (k, chapter, t) in (0..7).flat_map(|k| [0., 1., 3.].map(|c| (k, c))).flat_map(|(k, c)| [0., 0.4, 1.].map(|t| (k, c, t))) {
            let draw = simulation(plain([30, 40, 60, 255]), [1.6, t, k as f32, chapter, 0.5]);
            let mut light = 0f32;
            for (x, y) in (0..24).flat_map(|x| (0..24).map(move |y| (x, y))) {
                let c = draw([(x as f32 + 0.5) / 24., (y as f32 + 0.5) / 24.]);
                assert!(c.iter().all(|v| v.is_finite()), "{k} {chapter} {t}");
                light = light.max(c[0]);
            }
            assert!(light > 0.1, "{k} {chapter} {t}: black");
        }
    }
    #[test]
    fn textures_are_read_between_their_pixels() {
        let t = Texture { size: [2, 1], rgba: vec![0, 0, 0, 255, 200, 200, 200, 255] };
        assert!((t.rgb([0.5, 0.5])[0] - 100. / 255.).abs() < 1e-3);
        assert_eq!((t.rgb([0., 0.])[0], t.rgb([1., 1.])[0]), (0., 200. / 255.));
        assert_eq!(paint([2, 1], |uv| [uv[0], 2., -1.]), [64, 255, 0, 255, 191, 255, 0, 255]);
    }
}
