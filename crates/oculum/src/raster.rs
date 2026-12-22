//! CPU rasterizers for perimetry maps, procedural scene art, optics diagrams and blur previews.
//! Output feeds Rune `Pixels` images and the scene compositor shader textures.

use oculum_optics::{FocusSide, OpticsEvaluation, RayTraceResult, RefractionClass, SurfaceName};
use oculum_vision::{
    AuraMode, CorticalMark, Eye, FieldModel, MonocularEye, ScenarioFrame, ScenarioFrameOptions, ScenarioId,
    evaluate_eye, evaluate_field, frame_for_scenario, sample_field_bounds,
};
use rune::Pixels;

use crate::state::VisionScene;

pub const PERIM_W: usize = 320;
pub const PERIM_H: usize = 288;
pub const SCENE_W: usize = 320;
pub const SCENE_H: usize = 320;
pub const FIELD_N: usize = 224;
pub const DIAG_W: usize = 900;
pub const DIAG_H: usize = 380;
pub const BLUR_W: usize = 440;
pub const BLUR_H: usize = 300;

/* -------------------------------------------------------------------------- */
/* 5×7 bitmap font                                                            */
/* -------------------------------------------------------------------------- */

const fn glyph(ch: u8) -> [u8; 7] {
    match ch {
        b'A' => [0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        b'B' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110],
        b'C' => [0b01110, 0b10001, 0b10000, 0b10000, 0b10000, 0b10001, 0b01110],
        b'D' => [0b11110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b11110],
        b'E' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111],
        b'F' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000],
        b'G' => [0b01110, 0b10001, 0b10000, 0b10111, 0b10001, 0b10001, 0b01111],
        b'H' => [0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        b'I' => [0b01110, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        b'J' => [0b00111, 0b00010, 0b00010, 0b00010, 0b00010, 0b10010, 0b01100],
        b'K' => [0b10001, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0b10001],
        b'L' => [0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111],
        b'M' => [0b10001, 0b11011, 0b10101, 0b10101, 0b10001, 0b10001, 0b10001],
        b'N' => [0b10001, 0b11001, 0b10101, 0b10011, 0b10001, 0b10001, 0b10001],
        b'O' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        b'P' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000],
        b'Q' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10101, 0b10010, 0b01101],
        b'R' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001],
        b'S' => [0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110],
        b'T' => [0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100],
        b'U' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        b'V' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100],
        b'W' => [0b10001, 0b10001, 0b10001, 0b10101, 0b10101, 0b11011, 0b10001],
        b'X' => [0b10001, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b10001],
        b'Y' => [0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00100],
        b'Z' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0b11111],
        b'0' => [0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110],
        b'1' => [0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        b'2' => [0b01110, 0b10001, 0b00001, 0b00010, 0b00100, 0b01000, 0b11111],
        b'3' => [0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110],
        b'4' => [0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010],
        b'5' => [0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110],
        b'6' => [0b00110, 0b01000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110],
        b'7' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000],
        b'8' => [0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110],
        b'9' => [0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00010, 0b01100],
        b'.' => [0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b01100, 0b01100],
        b',' => [0b00000, 0b00000, 0b00000, 0b00000, 0b00110, 0b00100, 0b01000],
        b':' => [0b00000, 0b01100, 0b01100, 0b00000, 0b01100, 0b01100, 0b00000],
        b'-' | 0x80 => [0b00000, 0b00000, 0b00000, 0b11111, 0b00000, 0b00000, 0b00000],
        b'/' => [0b00001, 0b00010, 0b00010, 0b00100, 0b01000, 0b01000, 0b10000],
        b'\'' => [0b00100, 0b00100, 0b01000, 0b00000, 0b00000, 0b00000, 0b00000],
        b'!' => [0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00000, 0b00100],
        b'?' => [0b01110, 0b10001, 0b00001, 0b00010, 0b00100, 0b00000, 0b00100],
        b'(' => [0b00010, 0b00100, 0b01000, 0b01000, 0b01000, 0b00100, 0b00010],
        b')' => [0b01000, 0b00100, 0b00010, 0b00010, 0b00010, 0b00100, 0b01000],
        b'%' => [0b11001, 0b11010, 0b00010, 0b00100, 0b01000, 0b01011, 0b10011],
        b'+' => [0b00000, 0b00100, 0b00100, 0b11111, 0b00100, 0b00100, 0b00000],
        b'=' => [0b00000, 0b00000, 0b11111, 0b00000, 0b11111, 0b00000, 0b00000],
        b'<' => [0b00010, 0b00100, 0b01000, 0b10000, 0b01000, 0b00100, 0b00010],
        b'>' => [0b01000, 0b00100, 0b00010, 0b00001, 0b00010, 0b00100, 0b01000],
        0xb0 => [0b01100, 0b10010, 0b10010, 0b01100, 0b00000, 0b00000, 0b00000],
        0x81 => [0b00000, 0b00000, 0b01100, 0b01100, 0b00000, 0b00000, 0b00000],
        0xb7 => [0b00000, 0b01110, 0b01110, 0b01110, 0b01110, 0b01110, 0b00000],
        0x82 => [0b00000, 0b00100, 0b00010, 0b11111, 0b00010, 0b00100, 0b00000],
        0x83 => [0b00100, 0b00100, 0b11111, 0b00100, 0b00100, 0b00000, 0b11111],
        0x84 => [0b00000, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b00000],
        b'_' => [0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b11111],
        _ => [0; 7],
    }
}

fn glyph_for(ch: char) -> [u8; 7] {
    match ch {
        '—' | '–' => glyph(0x80),
        '·' => glyph(0x81),
        '→' => glyph(0x82),
        '±' => glyph(0x83),
        '×' => glyph(0x84),
        '•' => glyph(0xb7),
        '−' => glyph(b'-'),
        '%' => glyph(b'%'),
        '°' => glyph(0xb0),
        c if c.is_ascii_alphanumeric() => glyph(c.to_ascii_uppercase() as u8),
        c if c.is_ascii() => glyph(c as u8),
        _ => glyph(b' '),
    }
}

pub fn text_width(s: &str, scale: i32) -> i32 {
    let n = s.chars().count() as i32;
    if n == 0 { 0 } else { n * 6 * scale - scale }
}

/* -------------------------------------------------------------------------- */
/* Canvas                                                                     */
/* -------------------------------------------------------------------------- */

#[derive(Clone)]
pub struct Canvas {
    /// Device-pixel size (logical size × `s`).
    pub w: i32,
    pub h: i32,
    pub px: Vec<u8>,
    /// Supersampling factor: drawing calls take logical coordinates and are rasterised at `s`×
    /// so diagrams stay crisp on HiDPI screens (`set`/`blend`/`add` stay in device pixels).
    pub s: i32,
}

#[derive(Clone, Copy)]
pub struct Rgb(pub f32, pub f32, pub f32);

impl Rgb {
    pub const fn new(r: f32, g: f32, b: f32) -> Self {
        Self(r, g, b)
    }
    pub fn lerp(self, other: Self, t: f32) -> Self {
        Self(
            self.0 + (other.0 - self.0) * t,
            self.1 + (other.1 - self.1) * t,
            self.2 + (other.2 - self.2) * t,
        )
    }
}

impl Canvas {
    pub fn new(w: usize, h: usize, bg: [u8; 3]) -> Self {
        Self::new_scaled(w, h, bg, 1)
    }

    /// Logical `w`×`h` canvas rasterised at `s`× resolution.
    pub fn new_scaled(w: usize, h: usize, bg: [u8; 3], s: i32) -> Self {
        let s = s.max(1);
        let (w, h) = (w * s as usize, h * s as usize);
        let mut px = vec![0_u8; w * h * 4];
        for i in 0..w * h {
            px[i * 4] = bg[0];
            px[i * 4 + 1] = bg[1];
            px[i * 4 + 2] = bg[2];
            px[i * 4 + 3] = 255;
        }
        Self { w: w as i32, h: h as i32, px, s }
    }

    /// Blend one *logical* pixel (an s×s block of device pixels).
    pub fn blend_l(&mut self, x: i32, y: i32, c: Rgb, a: f32) {
        for dy in 0..self.s {
            for dx in 0..self.s {
                self.blend(x * self.s + dx, y * self.s + dy, c, a);
            }
        }
    }

    #[inline]
    pub fn set(&mut self, x: i32, y: i32, c: Rgb) {
        if x < 0 || y < 0 || x >= self.w || y >= self.h {
            return;
        }
        let i = ((y * self.w + x) * 4) as usize;
        self.px[i] = (c.0.clamp(0.0, 255.0)) as u8;
        self.px[i + 1] = (c.1.clamp(0.0, 255.0)) as u8;
        self.px[i + 2] = (c.2.clamp(0.0, 255.0)) as u8;
        self.px[i + 3] = 255;
    }

    #[inline]
    pub fn blend(&mut self, x: i32, y: i32, c: Rgb, a: f32) {
        if x < 0 || y < 0 || x >= self.w || y >= self.h || a <= 0.0 {
            return;
        }
        let i = ((y * self.w + x) * 4) as usize;
        let a = a.clamp(0.0, 1.0);
        let r = f32::from(self.px[i]) * (1.0 - a) + c.0 * a;
        let g = f32::from(self.px[i + 1]) * (1.0 - a) + c.1 * a;
        let b = f32::from(self.px[i + 2]) * (1.0 - a) + c.2 * a;
        self.px[i] = r.clamp(0.0, 255.0) as u8;
        self.px[i + 1] = g.clamp(0.0, 255.0) as u8;
        self.px[i + 2] = b.clamp(0.0, 255.0) as u8;
    }

    #[inline]
    pub fn add(&mut self, x: i32, y: i32, c: Rgb, a: f32) {
        if x < 0 || y < 0 || x >= self.w || y >= self.h || a <= 0.0 {
            return;
        }
        let i = ((y * self.w + x) * 4) as usize;
        self.px[i] = (f32::from(self.px[i]) + c.0 * a).clamp(0.0, 255.0) as u8;
        self.px[i + 1] = (f32::from(self.px[i + 1]) + c.1 * a).clamp(0.0, 255.0) as u8;
        self.px[i + 2] = (f32::from(self.px[i + 2]) + c.2 * a).clamp(0.0, 255.0) as u8;
    }

    pub fn fill_rect(&mut self, x: i32, y: i32, w: i32, h: i32, c: Rgb, a: f32) {
        let k = self.s;
        let (x, y, w, h) = (x * k, y * k, w * k, h * k);
        let x0 = x.max(0);
        let y0 = y.max(0);
        let x1 = (x + w).min(self.w);
        let y1 = (y + h).min(self.h);
        for yy in y0..y1 {
            for xx in x0..x1 {
                self.blend(xx, yy, c, a);
            }
        }
    }

    pub fn vgrad(&mut self, x: i32, y: i32, w: i32, h: i32, top: Rgb, bottom: Rgb) {
        for yy in y.max(0)..(y + h).min(self.h / self.s) {
            let t = (yy - y) as f32 / (h - 1).max(1) as f32;
            self.fill_rect(x, yy, w, 1, top.lerp(bottom, t), 1.0);
        }
    }

    pub fn vgrad_alpha(&mut self, x: i32, y: i32, w: i32, h: i32, top: Rgb, bottom: Rgb, a0: f32, a1: f32) {
        for yy in y.max(0)..(y + h).min(self.h / self.s) {
            let t = (yy - y) as f32 / (h - 1).max(1) as f32;
            self.fill_rect(x, yy, w, 1, top.lerp(bottom, t), a0 + (a1 - a0) * t);
        }
    }

    pub fn circle(&mut self, cx: f32, cy: f32, r: f32, c: Rgb, a: f32) {
        let k = self.s as f32;
        let (cx, cy, r) = (cx * k, cy * k, r * k);
        let x0 = (cx - r).floor() as i32;
        let x1 = (cx + r).ceil() as i32;
        let y0 = (cy - r).floor() as i32;
        let y1 = (cy + r).ceil() as i32;
        for y in y0..=y1 {
            for x in x0..=x1 {
                let d = ((x as f32 + 0.5 - cx).powi(2) + (y as f32 + 0.5 - cy).powi(2)).sqrt();
                if d <= r + 0.3 {
                    let edge = (r + 0.3 - d).clamp(0.0, 1.0);
                    self.blend(x, y, c, a * edge);
                }
            }
        }
    }

    pub fn glow(&mut self, cx: f32, cy: f32, r: f32, c: Rgb, power: f32, strength: f32) {
        let k = self.s as f32;
        let (cx, cy, r) = (cx * k, cy * k, r * k);
        let x0 = (cx - r).floor() as i32;
        let x1 = (cx + r).ceil() as i32;
        let y0 = (cy - r).floor() as i32;
        let y1 = (cy + r).ceil() as i32;
        for y in y0..=y1 {
            for x in x0..=x1 {
                let d = ((x as f32 + 0.5 - cx).powi(2) + (y as f32 + 0.5 - cy).powi(2)).sqrt() / r;
                if d <= 1.0 {
                    let f = (1.0 - d).powf(power) * strength;
                    self.add(x, y, c, f);
                }
            }
        }
    }

    pub fn line(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, c: Rgb, width: f32, a: f32) {
        let dx = x1 - x0;
        let dy = y1 - y0;
        let len = dx.hypot(dy);
        let steps = (len * 1.35 * self.s as f32).ceil().max(1.0) as i32;
        let r = (width / 2.0).max(0.45);
        for i in 0..=steps {
            let t = i as f32 / steps as f32;
            self.circle(x0 + dx * t, y0 + dy * t, r, c, a);
        }
    }

    pub fn dashed_line(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, c: Rgb, width: f32, a: f32, dash: f32, gap: f32) {
        let dx = x1 - x0;
        let dy = y1 - y0;
        let len = dx.hypot(dy);
        let mut d = 0.0;
        while d < len {
            let e = (d + dash).min(len);
            let t0 = d / len;
            let t1 = e / len;
            self.line(x0 + dx * t0, y0 + dy * t0, x0 + dx * t1, y0 + dy * t1, c, width, a);
            d += dash + gap;
        }
    }

    /// Draw uppercase bitmap text. `align`: 0 left, 1 center, 2 right. `y` is the top of the glyphs.
    pub fn text(&mut self, s: &str, x: i32, y: i32, scale: i32, c: Rgb, a: f32, align: i32) {
        let w = text_width(s, scale);
        let mut cx = match align {
            1 => x - w / 2,
            2 => x - w,
            _ => x,
        } * self.s;
        let y = y * self.s;
        let scale = scale.max(1) * self.s;
        for ch in s.chars() {
            let rows = glyph_for(ch);
            for (ry, bits) in rows.iter().enumerate() {
                for col in 0..5 {
                    if (bits >> (4 - col)) & 1 != 0 {
                        let px0 = cx + col * scale;
                        let py0 = y + ry as i32 * scale;
                        for sy in 0..scale {
                            for sx in 0..scale {
                                self.blend(px0 + sx, py0 + sy, c, a);
                            }
                        }
                    }
                }
            }
            cx += 6 * scale;
        }
    }

    /// Hand the finished pixels to the texture (moves the buffer — no per-frame copy).
    pub fn write_to(self, px: &Pixels) {
        px.set(self.w as u32, self.h as u32, self.px);
    }
}

/* -------------------------------------------------------------------------- */
/* Caches                                                                     */
/* -------------------------------------------------------------------------- */

pub struct Caches {
    pub scene_base: [Pixels; 4],
    pub optics_diagram: Pixels,
    pub optics_blur: Pixels,
    pub optics_snellen: Vec<u8>,
    pub flash_circuit: Pixels,
    pub flash_view: Pixels,
}

impl Caches {
    pub fn new() -> Self {
        let bases = VisionScene::ALL.map(|scene| {
            let px = Pixels::new();
            #[cfg(not(target_arch = "wasm32"))]
            px.set((2 * SCENE_W) as u32, (2 * SCENE_H) as u32, render_scene_base(scene));
            #[cfg(target_arch = "wasm32")]
            if scene == VisionScene::Night {
                // Simulation may bind this texture before the worker returns.
                px.set(1, 1, vec![8, 10, 16, 255]);
            }
            px
        });
        Self {
            scene_base: bases,
            optics_diagram: Pixels::new(),
            optics_blur: Pixels::new(),
            optics_snellen: make_snellen_base(),
            flash_circuit: Pixels::new(),
            flash_view: Pixels::new(),
        }
    }
}

/* -------------------------------------------------------------------------- */
/* Perimetry                                                                  */
/* -------------------------------------------------------------------------- */

pub fn render_perimetry(model: &FieldModel, eye: MonocularEye, t_sec: f64) -> Vec<u8> {
    // Rendered at 2x (and a 2x denser field grid) so scotoma edges stay crisp on HiDPI screens.
    let w = (PERIM_W * 2) as i32;
    let h = (PERIM_H * 2) as i32;
    let gw = 192usize;
    let gh = 172usize;
    let grid = sample_field_bounds(model, t_sec, gw, gh, 100.0, 90.0);
    let mut cv = Canvas::new(PERIM_W * 2, PERIM_H * 2, [6, 10, 17]);
    let pad = 36.0_f32;
    let s = ((w as f32 - 2.0 * pad) / 200.0).min((h as f32 - 2.0 * pad) / 180.0);
    let cx = w as f32 / 2.0;
    let cy = h as f32 / 2.0;

    // background radial gradient + field raster in one pass
    let bg_in = Rgb::new(12.0, 20.0, 32.0);
    let bg_out = Rgb::new(5.0, 8.0, 14.0);
    let def = Rgb::new(6.0, 9.0, 15.0);

    let bil = |arr: &[f32], gx: f32, gy: f32, default: f32| -> f32 {
        if gx < 0.0 || gy < 0.0 || gx > (gw - 1) as f32 || gy > (gh - 1) as f32 {
            return default;
        }
        let x0 = gx.floor() as usize;
        let y0 = gy.floor() as usize;
        let x1 = (x0 + 1).min(gw - 1);
        let y1 = (y0 + 1).min(gh - 1);
        let fx = gx - x0 as f32;
        let fy = gy - y0 as f32;
        let a = arr[y0 * gw + x0] * (1.0 - fx) + arr[y0 * gw + x1] * fx;
        let b = arr[y1 * gw + x0] * (1.0 - fx) + arr[y1 * gw + x1] * fx;
        a * (1.0 - fy) + b * fy
    };

    for py in 0..h {
        for px in 0..w {
            let bd = (((px as f32 - cx).powi(2) + (py as f32 - cy).powi(2)).sqrt()
                / (w.max(h) as f32 * 0.65))
                .clamp(0.0, 1.0);
            let mut c = bg_in.lerp(bg_out, bd);
            let fx = (px as f32 + 0.5 - cx) / s;
            let fy = -(py as f32 + 0.5 - cy) / s;
            if fx.abs() <= 100.0 && fy.abs() <= 90.0 {
                let gx = (fx + 100.0) / 200.0 * gw as f32 - 0.5;
                let gy = (90.0 - fy) / 180.0 * gh as f32 - 0.5;
                let b_u8 = |gx: f32, gy: f32| -> f32 {
                    if gx < 0.0 || gy < 0.0 || gx > (gw - 1) as f32 || gy > (gh - 1) as f32 {
                        return 0.0;
                    }
                    let x0 = gx.floor() as usize;
                    let y0 = gy.floor() as usize;
                    let x1 = (x0 + 1).min(gw - 1);
                    let y1 = (y0 + 1).min(gh - 1);
                    let fx = gx - x0 as f32;
                    let fy = gy - y0 as f32;
                    let a = f32::from(grid.in_field[y0 * gw + x0]) * (1.0 - fx) + f32::from(grid.in_field[y0 * gw + x1]) * fx;
                    let b = f32::from(grid.in_field[y1 * gw + x0]) * (1.0 - fx) + f32::from(grid.in_field[y1 * gw + x1]) * fx;
                    a * (1.0 - fy) + b * fy
                };
                let infl = b_u8(gx, gy);
                if infl > 0.02 {
                    let t = bil(&grid.transmission, gx, gy, 1.0).clamp(0.0, 1.0);
                    let glow = bil(&grid.glow, gx, gy, 0.0).clamp(0.0, 2.2);
                    let ecc = (fx.hypot(fy) / 92.0).min(1.0);
                    let vr = 236.0 - 28.0 * ecc;
                    let vg = 221.0 - 28.0 * ecc;
                    let vb = 192.0 - 34.0 * ecc;
                    let mut r = def.0 + (vr - def.0) * t;
                    let mut g = def.1 + (vg - def.1) * t;
                    let mut b = def.2 + (vb - def.2) * t;
                    if glow > 0.004 {
                        let add = glow.min(1.0);
                        r = (r + 255.0 * add * 0.95 + 40.0 * glow).min(255.0);
                        g = (g + 196.0 * add * 0.9 + 34.0 * glow).min(255.0);
                        b = (b + 96.0 * add * 0.8 + 18.0 * glow).min(255.0);
                    }
                    if t > 0.12 && t < 0.82 {
                        r = (r + 26.0 * (1.0 - (t - 0.45).abs() / 0.4)).min(255.0);
                    }
                    c = c.lerp(Rgb::new(r, g, b), infl.clamp(0.0, 1.0));
                }
            }
            cv.set(px, py, c);
        }
    }

    // polar grid
    let grid_col = Rgb::new(9.0, 14.0, 22.0);
    let max_r = 96.0_f32;
    for py in (cy - max_r * s - 2.0).max(0.0) as i32..=(cy + max_r * s + 2.0).min(h as f32 - 1.0) as i32 {
        for px in (cx - max_r * s - 2.0).max(0.0) as i32..=(cx + max_r * s + 2.0).min(w as f32 - 1.0) as i32 {
            let dx = px as f32 + 0.5 - cx;
            let dy = py as f32 + 0.5 - cy;
            let dist = dx.hypot(dy);
            let rdeg = dist / s;
            if rdeg > max_r {
                continue;
            }
            let mut alpha = 0.0_f32;
            for ring in [10.0_f32, 20.0, 30.0, 45.0, 60.0, 90.0] {
                let major = ring == 30.0 || ring == 60.0 || ring == 90.0;
                let half_w = if major { 0.62 } else { 0.42 } * 1.0;
                if (rdeg - ring).abs() < half_w {
                    alpha = alpha.max(if major { 0.42 } else { 0.22 });
                }
            }
            let deg = dy.atan2(dx).to_degrees();
            let nearest = (deg / 30.0).round() * 30.0;
            let diff = (deg - nearest).abs();
            let ang_w = (diff.to_radians().sin().abs()) * dist;
            let major = (nearest as i32).rem_euclid(90) == 0;
            if dist > 4.0 && ang_w < if major { 1.4 } else { 1.0 } {
                alpha = alpha.max(if major { 0.34 } else { 0.15 });
            }
            if alpha > 0.0 {
                cv.blend(px, py, grid_col, alpha);
            }
        }
    }

    // blind spot ring (dashed amber)
    let bs = oculum_vision::blind_spot_for(eye);
    let bx = cx + bs.x as f32 * s;
    let by = cy - bs.y as f32 * s;
    let brx = 3.5 * s;
    let bry = 4.6 * s;
    let amber = Rgb::new(246.0, 180.0, 91.0);
    for py in (by - bry - 2.0) as i32..=(by + bry + 2.0) as i32 {
        for px in (bx - brx - 2.0) as i32..=(bx + brx + 2.0) as i32 {
            let dx = (px as f32 + 0.5 - bx) / brx;
            let dy = (py as f32 + 0.5 - by) / bry;
            let q = dx.hypot(dy);
            let mean_r = (brx * bry).sqrt();
            let dd = (q - 1.0) * mean_r;
            if dd.abs() < 2.0 {
                let theta = dy.atan2(dx);
                let dash = ((theta / std::f32::consts::TAU * 22.0).rem_euclid(1.0)) > 0.42;
                if dash {
                    cv.blend(px, py, amber, 0.85 * (1.0 - dd.abs() * 0.18));
                }
            }
        }
    }

    // fixation crosshair
    let dark = Rgb::new(8.0, 12.0, 18.0);
    cv.line(cx - 18.0, cy, cx + 18.0, cy, dark, 2.8, 0.8);
    cv.line(cx, cy - 18.0, cx, cy + 18.0, dark, 2.8, 0.8);
    cv.circle(cx, cy, 4.8, Rgb::new(227.0, 93.0, 79.0), 1.0);

    // vignette
    for py in 0..h {
        for px in 0..w {
            let d = ((px as f32 - cx).powi(2) + (py as f32 - cy).powi(2)).sqrt() / (w.max(h) as f32 * 0.62);
            let v = 1.0 - 0.35 * ((d - 0.55) / 0.45).clamp(0.0, 1.0).powi(2);
            let i = ((py * w + px) * 4) as usize;
            let darken = v;
            cv.px[i] = (f32::from(cv.px[i]) * darken) as u8;
            cv.px[i + 1] = (f32::from(cv.px[i + 1]) * darken) as u8;
            cv.px[i + 2] = (f32::from(cv.px[i + 2]) * darken) as u8;
        }
    }

    // labels — note the temporal field is on the right for OD and on the left for OS.
    let label_c = Rgb::new(178.0, 194.0, 212.0);
    let dim_c = Rgb::new(120.0, 140.0, 160.0);
    cv.text("SUPERIOR", cx as i32, 10, 2, label_c, 0.72, 1);
    cv.text("INFERIOR", cx as i32, h - 24, 2, label_c, 0.72, 1);
    let left = if eye == MonocularEye::OD { "NASAL" } else { "TEMPORAL" };
    let right = if eye == MonocularEye::OD { "TEMPORAL" } else { "NASAL" };
    cv.text(left, 8, h - 36, 2, label_c, 0.70, 0);
    cv.text(right, w - 8, h - 36, 2, label_c, 0.70, 2);
    for deg in [-90i32, -60, -30, 30, 60, 90] {
        let tx = cx + deg as f32 * s;
        cv.text(&format!("{}°", deg.abs()), tx as i32, (cy - 20.0) as i32, 2, dim_c, 0.55, 1);
    }
    cv.text(eye.as_str(), 16, 12, 4, Rgb::new(246.0, 180.0, 91.0), 0.95, 0);
    cv.text("BLIND SPOT", bx as i32, (by - bry - 22.0) as i32, 2, amber, 0.78, 1);

    cv.px
}

/* -------------------------------------------------------------------------- */
/* Scene field map (texture for first-person compositor)                      */
/* -------------------------------------------------------------------------- */

pub fn render_scene_field(
    od: &FieldModel,
    os: &FieldModel,
    eye: Eye,
    t_sec: f64,
    half_fov_deg: f64,
) -> Vec<u8> {
    let n = FIELD_N;
    let fov = half_fov_deg.max(1.0);
    let mut out = vec![0_u8; n * n * 4];
    for py in 0..n {
        let fy = 1.0 - 2.0 * (py as f64 + 0.5) / n as f64;
        let y = fy * fov;
        for px in 0..n {
            let fx = 2.0 * (px as f64 + 0.5) / n as f64 - 1.0;
            let x = fx * fov;
            let s = evaluate_eye(eye, od, os, x, y, t_sec);
            let i = (py * n + px) * 4;
            out[i] = (s.transmission.clamp(0.0, 1.0) * 255.0).round() as u8;
            out[i + 1] = ((s.glow.clamp(0.0, 3.0) / 3.0) * 255.0).round() as u8;
            out[i + 2] = (s.distortion.clamp(0.0, 1.0) * 255.0).round() as u8;
            out[i + 3] = if s.in_field { 255 } else { 0 };
        }
    }
    out
}

/* -------------------------------------------------------------------------- */
/* Procedural first-person scenes (320×320)                                   */
/* -------------------------------------------------------------------------- */

fn hash2(x: u32, y: u32) -> f32 {
    let mut h = x.wrapping_mul(374_761_393).wrapping_add(y.wrapping_mul(668_265_263));
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    ((h ^ (h >> 16)) & 0xffff) as f32 / 65535.0
}

fn draw_wrapped(cv: &mut Canvas, text: &str, x: i32, y: i32, max_w: i32, line_h: i32, max_lines: i32, scale: i32, c: Rgb, a: f32) {
    let mut cy = y;
    let mut line = String::new();
    let mut count = 0;
    for word in text.split_whitespace() {
        let test = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
        if text_width(&test, scale) > max_w && !line.is_empty() {
            cv.text(&line, x, cy, scale, c, a, 0);
            cy += line_h;
            count += 1;
            if count >= max_lines {
                return;
            }
            line = word.to_string();
        } else {
            line = test;
        }
    }
    if !line.is_empty() && count < max_lines {
        cv.text(&line, x, cy, scale, c, a, 0);
    }
}

fn draw_amsler(cv: &mut Canvas) {
    let s = SCENE_W as i32;
    cv.fill_rect(0, 0, s, s, Rgb::new(242.0, 236.0, 223.0), 1.0);
    for y in 0..s {
        for x in 0..s {
            let n = hash2(x as u32, y as u32);
            if n > 0.86 {
                let a = 0.03 + (n - 0.86) * 0.25;
                cv.blend_l(x, y, Rgb::new(120.0, 108.0, 88.0), a);
            }
        }
    }
    let margin = (s as f32 * 0.075) as i32;
    let n = 20;
    let cell = (s - 2 * margin) as f32 / n as f32;
    let linec = Rgb::new(30.0, 34.0, 42.0);
    for i in 0..=n {
        let p = margin as f32 + i as f32 * cell;
        cv.line(margin as f32, p, (s - margin) as f32, p, linec, 1.15, 0.82);
        cv.line(p, margin as f32, p, (s - margin) as f32, linec, 1.15, 0.82);
    }
    let mid = s as f32 / 2.0;
    cv.line(margin as f32, mid, (s - margin) as f32, mid, Rgb::new(22.0, 25.0, 32.0), 1.8, 0.95);
    cv.line(mid, margin as f32, mid, (s - margin) as f32, Rgb::new(22.0, 25.0, 32.0), 1.8, 0.95);
    cv.glow(mid, mid, s as f32 * 0.03, Rgb::new(214.0, 54.0, 44.0), 2.0, 0.9);
    cv.circle(mid, mid, s as f32 * 0.010, Rgb::new(200.0, 57.0, 47.0), 1.0);
    cv.text("AMSLER-STYLE GRID · CENTRAL FIELD", margin, (margin as f32 * 0.72) as i32, 1, Rgb::new(52.0, 56.0, 64.0), 0.8, 0);
    cv.text("FIXATE THE RED DOT", s - margin, s - margin + 2, 1, Rgb::new(52.0, 56.0, 64.0), 0.8, 2);
}

fn draw_reading(cv: &mut Canvas) {
    let s = SCENE_W as i32;
    cv.fill_rect(0, 0, s, s, Rgb::new(245.0, 240.0, 228.0), 1.0);
    for y in 0..s {
        for x in 0..s {
            let n = hash2(x as u32 * 3 + 7, y as u32 + 11);
            if n > 0.9 {
                cv.blend_l(x, y, Rgb::new(120.0, 106.0, 84.0), 0.035);
            }
        }
    }
    let m = (s as f32 * 0.055) as i32;
    cv.line(m as f32, m as f32, (s - m) as f32, m as f32, Rgb::new(90.0, 76.0, 58.0), 1.0, 0.28);
    cv.line(m as f32, (s - m) as f32, (s - m) as f32, (s - m) as f32, Rgb::new(90.0, 76.0, 58.0), 1.0, 0.28);
    cv.line(m as f32, m as f32, m as f32, (s - m) as f32, Rgb::new(90.0, 76.0, 58.0), 1.0, 0.28);
    cv.line((s - m) as f32, m as f32, (s - m) as f32, (s - m) as f32, Rgb::new(90.0, 76.0, 58.0), 1.0, 0.28);
    let x = (s as f32 * 0.105) as i32;
    let width = (s as f32 * 0.79) as i32;
    cv.text("VISION LAB · READING CARD", x, (s as f32 * 0.095) as i32, 1, Rgb::new(150.0, 88.0, 40.0), 0.9, 0);
    cv.text("THE RETINA", x, (s as f32 * 0.145) as i32, 3, Rgb::new(21.0, 24.0, 30.0), 1.0, 0);
    cv.text("AT WORK", x, (s as f32 * 0.145) as i32 + 24, 3, Rgb::new(21.0, 24.0, 30.0), 1.0, 0);
    cv.fill_rect(x, (s as f32 * 0.295) as i32, (width as f32 * 0.30) as i32, 2, Rgb::new(180.0, 78.0, 30.0), 0.75);
    let body = "EVERY PHOTON CROSSES THE TEAR FILM CORNEA AQUEOUS LENS AND VITREOUS BEFORE IT REACHES A ROD OR CONE THE FOVEA PACKS CONES SO TIGHTLY THAT IT READS THESE WORDS WHILE THE OPTIC DISC HAS NO PHOTORECEPTORS AT ALL WHEN A TINY PATCH OF RETINA LOSES ITS BLOOD SUPPLY OR ITS PHOTORECEPTORS A FIXED DEAD PIXEL APPEARS IN THE FIELD INVISIBLE TO ROUTINE IMAGING YET IMPOSSIBLE TO IGNORE WHEN IT LANDS ON A LETTER";
    draw_wrapped(cv, body, x, (s as f32 * 0.335) as i32, width, 15, 12, 1, Rgb::new(27.0, 29.0, 34.0), 0.94);
    cv.text("A SCOTOMA IS SEEN ONLY BY THE PERSON WHO HAS IT", x, (s as f32 * 0.845) as i32, 1, Rgb::new(140.0, 80.0, 36.0), 0.9, 0);
    cv.text("OCULUM · 2026", x, (s as f32 * 0.90) as i32, 1, Rgb::new(70.0, 72.0, 78.0), 0.65, 0);
}

fn draw_night(cv: &mut Canvas) {
    let s = SCENE_W as i32;
    let horizon = (s as f32 * 0.66) as i32;
    cv.vgrad(0, 0, s, horizon, Rgb::new(3.0, 6.0, 17.0), Rgb::new(18.0, 33.0, 59.0));
    for i in 0..90u32 {
        let x = (hash2(i, 1) * s as f32) as i32;
        let y = (hash2(i, 2) * s as f32 * 0.35) as i32;
        let a = 0.12 + hash2(i, 3) * 0.4;
        cv.blend_l(x, y, Rgb::new(220.0, 232.0, 255.0), a);
    }
    let buildings: [(f32, f32, f32, f32); 7] = [
        (0.02, 0.38, 0.13, 0.34),
        (0.16, 0.31, 0.11, 0.41),
        (0.29, 0.42, 0.10, 0.30),
        (0.42, 0.26, 0.14, 0.46),
        (0.58, 0.39, 0.12, 0.33),
        (0.72, 0.30, 0.10, 0.42),
        (0.84, 0.40, 0.14, 0.32),
    ];
    let sf = s as f32;
    for (bi, &(bx, by, bw, bh)) in buildings.iter().enumerate() {
        let x0 = (sf * bx) as i32;
        let y0 = (sf * by) as i32;
        let w0 = (sf * bw) as i32;
        let h0 = (sf * bh) as i32;
        cv.fill_rect(x0, y0, w0, h0, Rgb::new(5.0, 9.0, 18.0), 1.0);
        let cols = (bw * 26.0).round().max(2.0) as i32;
        let rows = (bh * 32.0).round().max(3.0) as i32;
        for r in 0..rows {
            for c in 0..cols {
                let hsel = hash2(bi as u32 * 97 + (r * 17 + c * 31) as u32, 5);
                let hcol = hash2(bi as u32 * 41 + r as u32, c as u32 + 3);
                if hsel < 0.42 {
                    continue;
                }
                let wx = x0 as f32 + (c as f32 + 0.35) * (w0 as f32 / cols as f32);
                let wy = y0 as f32 + (r as f32 + 0.40) * (h0 as f32 / rows as f32);
                let ww = (w0 as f32 / cols as f32) * 0.42;
                let wh = (h0 as f32 / rows as f32) * 0.42;
                let col = if hcol > 0.4 { Rgb::new(255.0, 199.0, 109.0) } else { Rgb::new(140.0, 205.0, 255.0) };
                cv.fill_rect(wx as i32, wy as i32, ww.max(1.0) as i32, wh.max(1.0) as i32, col, 0.85);
            }
        }
    }
    // Neon sign with glow halo.
    let neon = Rgb::new(255.0, 120.0, 190.0);
    let nx = s / 2;
    let ny = (sf * 0.44) as i32;
    cv.text("OCULUM", nx + 2, ny + 2, 3, Rgb::new(0.0, 0.0, 0.0), 0.6, 1);
    for dx in [-2, -1, 0, 1, 2] {
        for dy in [-2, -1, 0, 1, 2] {
            cv.text("OCULUM", nx + dx, ny + dy, 3, neon, 0.10, 1);
        }
    }
    cv.text("OCULUM", nx, ny, 3, Rgb::new(255.0, 170.0, 215.0), 1.0, 1);
    cv.text("24 HR · VISION", nx, (sf * 0.505) as i32, 1, Rgb::new(120.0, 225.0, 255.0), 0.9, 1);
    // wet road
    cv.vgrad(0, horizon, s, s - horizon, Rgb::new(10.0, 15.0, 26.0), Rgb::new(5.0, 8.0, 15.0));
    for i in 0..5 {
        let y = (sf * (0.72 + i as f32 * 0.055)) as i32;
        let w = (sf * (0.07 + i as f32 * 0.03)) as i32;
        cv.fill_rect(s / 2 - w / 2, y, w, 3, Rgb::new(230.0, 225.0, 200.0), 0.35);
    }
    // street lamps
    for lx in [0.16_f32, 0.5, 0.84] {
        let x = sf * lx;
        let y = sf * if (lx - 0.5).abs() < 0.01 { 0.58 } else { 0.61 };
        cv.glow(x, y, sf * 0.10, Rgb::new(255.0, 200.0, 110.0), 2.2, 0.9);
        cv.circle(x, y, sf * 0.013, Rgb::new(255.0, 244.0, 214.0), 1.0);
        cv.fill_rect(x as i32 - 1, y as i32, 2, (sf * 0.18) as i32, Rgb::new(4.0, 7.0, 13.0), 0.9);
        cv.glow(x, sf * 0.87, sf * 0.05, Rgb::new(255.0, 190.0, 110.0), 1.4, 0.24);
        // vertical reflection smear
        for k in 0..24 {
            let yy = y as i32 + 4 + k * ((sf * 0.28) / 24.0) as i32;
            cv.fill_rect(x as i32 - (3 + k / 8), yy, 6 + k / 4, 2, Rgb::new(255.0, 200.0, 130.0), 0.05);
        }
    }
    // car lights
    for &(cx, cy, r, g, b) in &[
        (0.37_f32, 0.80_f32, 255.0_f32, 60.0_f32, 60.0_f32),
        (0.40, 0.80, 255.0, 60.0, 60.0),
        (0.66, 0.84, 255.0, 246.0, 220.0),
        (0.69, 0.84, 255.0, 246.0, 220.0),
    ] {
        cv.glow(sf * cx, sf * cy, sf * 0.055, Rgb::new(r, g, b), 2.0, 0.8);
        cv.circle(sf * cx, sf * cy, sf * 0.012, Rgb::new(r, g, b), 0.95);
    }
    // horizon haze
    cv.vgrad_alpha(0, (sf * 0.5) as i32, s, (sf * 0.22) as i32, Rgb::new(70.0, 110.0, 170.0), Rgb::new(70.0, 110.0, 170.0), 0.0, 0.0);
    for y in (sf * 0.52) as i32..(sf * 0.7) as i32 {
        let t = (y as f32 - sf * 0.52) / (sf * 0.18);
        let a = if t < 0.6 { t / 0.6 * 0.16 } else { (1.0 - (t - 0.6) / 0.4) * 0.16 };
        cv.fill_rect(0, y, s, 1, Rgb::new(70.0, 110.0, 170.0), a.max(0.0));
    }
}

fn draw_snellen_scene(cv: &mut Canvas) {
    let s = SCENE_W as i32;
    cv.fill_rect(0, 0, s, s, Rgb::new(244.0, 239.0, 226.0), 1.0);
    let m = (s as f32 * 0.05) as i32;
    let border = Rgb::new(40.0, 42.0, 48.0);
    cv.line(m as f32, m as f32, (s - m) as f32, m as f32, border, 1.0, 0.25);
    cv.line(m as f32, (s - m) as f32, (s - m) as f32, (s - m) as f32, border, 1.0, 0.25);
    cv.line(m as f32, m as f32, m as f32, (s - m) as f32, border, 1.0, 0.25);
    cv.line((s - m) as f32, m as f32, (s - m) as f32, (s - m) as f32, border, 1.0, 0.25);
    cv.text("SNELLEN · ILLUSTRATIVE", s / 2, (s as f32 * 0.075) as i32, 1, Rgb::new(18.0, 21.0, 27.0), 0.95, 1);
    let rows: [(&str, i32); 8] = [
        ("E", 7),
        ("F P", 5),
        ("T O Z", 4),
        ("L P E D", 3),
        ("P E C F D", 2),
        ("E D F C Z P", 2),
        ("F E L O P Z D", 1),
        ("D E F P O T E C", 1),
    ];
    let mut y = (s as f32 * 0.16) as i32;
    for (letters, scale) in rows {
        cv.text(letters, s / 2, y, scale, Rgb::new(16.0, 18.0, 24.0), 0.98, 1);
        y += (7 * scale + 8).max(11);
    }
    cv.text("20/200 → 20/20", s / 2, (s as f32 * 0.905) as i32, 1, Rgb::new(45.0, 48.0, 55.0), 0.65, 1);
}

pub fn render_scene_base(scene: VisionScene) -> Vec<u8> {
    // Rasterised at 2x so the first-person scene stays sharp when composited full-size.
    let mut cv = Canvas::new_scaled(SCENE_W, SCENE_H, [8, 10, 16], 2);
    match scene {
        VisionScene::Amsler => draw_amsler(&mut cv),
        VisionScene::Reading => draw_reading(&mut cv),
        VisionScene::Night => draw_night(&mut cv),
        VisionScene::Snellen => draw_snellen_scene(&mut cv),
    }
    cv.px
}

/* -------------------------------------------------------------------------- */
/* Optics: ray diagram and blur preview                                       */
/* -------------------------------------------------------------------------- */

/// Verdict drawn on the ray diagram. It uses the same dioptres as the readouts beside it.
fn focus_caption(ev: &OpticsEvaluation) -> String {
    let focus = match ev.focus {
        FocusSide::InFront => "FOCUS IN FRONT OF RETINA",
        FocusSide::OnRetina => "FOCUS ON RETINA",
        FocusSide::Behind => "FOCUS BEHIND RETINA",
    };
    if ev.accommodation_d > 0.05 {
        format!("{focus} · ACCOMMODATING {:.1} D", ev.accommodation_d)
    } else {
        format!("{focus} · {}", ev.classification.label().to_uppercase())
    }
}

pub fn render_optics_diagram(trace: &RayTraceResult, ev: &OpticsEvaluation) -> Canvas {
    let w = DIAG_W as f32;
    let h = DIAG_H as f32;
    // 2x supersampled so the ray diagram stays sharp at full panel width.
    let mut cv = Canvas::new_scaled(DIAG_W, DIAG_H, [6, 10, 17], 2);
    cv.vgrad(0, 0, DIAG_W as i32, DIAG_H as i32, Rgb::new(8.0, 13.0, 22.0), Rgb::new(5.0, 8.0, 14.0));

    let z_min = -2.5_f64;
    let z_max = 27.5_f64.max(trace.retina_z + 2.5);
    let s = ((w - 170.0) / (z_max - z_min) as f32).min((h - 76.0) / 14.5) as f64;
    let ox = 84.0 - z_min * s;
    let oy = h * 0.52;
    let mapx = |z: f64| -> f32 { (ox + z * s) as f32 };
    let mapy = |x: f64| -> f32 { (oy - x as f32 * s as f32) as f32 };

    // mm grid
    let gc = Rgb::new(150.0, 170.0, 196.0);
    for z in (0..=27).step_by(3) {
        let px = mapx(f64::from(z));
        cv.line(px, mapy(-7.2), px, mapy(7.2), gc, 1.0, 0.10);
        cv.text(&format!("{z}"), px as i32, DIAG_H as i32 - 28, 1, gc, 0.45, 1);
    }
    // optical axis dashed
    cv.dashed_line(mapx(-2.0), mapy(0.0), mapx(z_max), mapy(0.0), gc, 1.0, 0.30, 6.0, 6.0);
    cv.text("MM ALONG OPTICAL AXIS (Z FROM CORNEAL APEX)", mapx(0.0) as i32, DIAG_H as i32 - 14, 1, gc, 0.42, 0);

    // helper to get arc by name
    let arc_of = |name: SurfaceName| -> Vec<(f64, f64)> {
        trace
            .arcs
            .iter()
            .find(|a| a.surface.name == name)
            .map(|a| a.arc.iter().map(|p| (p.x, p.z)).collect())
            .unwrap_or_default()
    };
    let ca = arc_of(SurfaceName::CorneaAnterior);
    let cp = arc_of(SurfaceName::CorneaPosterior);
    let la = arc_of(SurfaceName::LensAnterior);
    let lp = arc_of(SurfaceName::LensPosterior);

    // fills between paired arcs (radial x -> horizontal z span)
    let fill_pair = |cv: &mut Canvas, a: &[(f64, f64)], b: &[(f64, f64)], col: Rgb, alpha: f32| {
        if a.len() != b.len() || a.is_empty() {
            return;
        }
        for i in 0..a.len() {
            let y = mapy(a[i].0);
            let z0 = mapx(a[i].1).min(mapx(b[i].1));
            let z1 = mapx(a[i].1).max(mapx(b[i].1));
            cv.fill_rect(z0 as i32, y as i32, (z1 - z0).max(1.0) as i32, 1, col, alpha);
        }
    };
    fill_pair(&mut cv, &ca, &cp, Rgb::new(112.0, 196.0, 232.0), 0.16);
    fill_pair(&mut cv, &la, &lp, Rgb::new(126.0, 190.0, 238.0), 0.13);

    let stroke_arc = |cv: &mut Canvas, pts: &[(f64, f64)], col: Rgb, width: f32, alpha: f32| {
        for pair in pts.windows(2) {
            cv.line(mapx(pair[0].1), mapy(pair[0].0), mapx(pair[1].1), mapy(pair[1].0), col, width, alpha);
        }
    };
    stroke_arc(&mut cv, &ca, Rgb::new(146.0, 225.0, 255.0), 2.2, 0.95);
    stroke_arc(&mut cv, &cp, Rgb::new(146.0, 225.0, 255.0), 1.3, 0.50);
    stroke_arc(&mut cv, &la, Rgb::new(190.0, 225.0, 255.0), 2.0, 0.9);
    stroke_arc(&mut cv, &lp, Rgb::new(190.0, 225.0, 255.0), 2.0, 0.75);

    // retina plane
    let rx = mapx(trace.retina_z);
    let pink = Rgb::new(255.0, 142.0, 142.0);
    cv.line(rx, mapy(-8.2), rx, mapy(8.2), pink, 3.0, 0.9);
    for k in 0..14 {
        let yy = mapy(-8.0 + f64::from(k) * 1.23);
        cv.line(rx, yy, rx + 10.0, yy, pink, 1.0, 0.28);
    }

    // rays
    for (idx, ray) in trace.rays.iter().enumerate() {
        if ray.error.is_some() {
            continue;
        }
        let edge = idx == 0 || idx + 1 == trace.rays.len();
        let col = if edge { Rgb::new(255.0, 190.0, 100.0) } else { Rgb::new(120.0, 224.0, 235.0) };
        let width = if edge { 1.4 } else { 1.0 };
        let alpha = if edge { 0.9 } else { 0.62 };
        for pair in ray.points.windows(2) {
            cv.line(mapx(pair[0].z), mapy(pair[0].x), mapx(pair[1].z), mapy(pair[1].x), col, width, alpha);
        }
    }

    // focus marker
    let fz = trace.paraxial_focus_z;
    if fz.is_finite() && fz > -2.0 && fz < z_max - 0.5 {
        let fx = mapx(fz);
        let fy = mapy(0.0);
        cv.circle(fx, fy, 4.2, Rgb::new(255.0, 229.0, 168.0), 1.0);
        cv.line(fx, fy - 12.0, fx, fy + 12.0, Rgb::new(255.0, 229.0, 168.0), 1.0, 0.55);
        cv.text("FOCUS", fx as i32, (fy - 26.0) as i32, 2, Rgb::new(255.0, 229.0, 168.0), 0.95, 1);
    }

    // retinal blur bracket
    let max_spot = trace.retinal_spot_mm / 2.0;
    if max_spot > 0.02 {
        let x = rx + 16.0;
        let orange = Rgb::new(255.0, 157.0, 107.0);
        cv.line(x, mapy(-max_spot), x, mapy(max_spot), orange, 2.0, 0.95);
        cv.line(x - 5.0, mapy(-max_spot), x + 5.0, mapy(-max_spot), orange, 2.0, 0.95);
        cv.line(x - 5.0, mapy(max_spot), x + 5.0, mapy(max_spot), orange, 2.0, 0.95);
        cv.text(&format!("SPOT {:.2} MM", trace.retinal_spot_mm), (x + 10.0) as i32, (mapy(0.0) + 14.0) as i32, 2, Rgb::new(255.0, 180.0, 138.0), 0.95, 0);
    }

    // labels
    let cyan = Rgb::new(190.0, 232.0, 248.0);
    cv.text("CORNEA", (mapx(0.1) - 18.0) as i32, (mapy(5.2) - 22.0) as i32, 2, cyan, 0.92, 1);
    cv.text("LENS", mapx(5.4) as i32, (mapy(5.2) - 22.0) as i32, 2, cyan, 0.92, 1);
    cv.text("RETINA", rx as i32, 12, 2, Rgb::new(255.0, 170.0, 170.0), 0.95, 1);
    cv.text(&format!("AXIAL LENGTH {:.1} MM", trace.retina_z), rx as i32 + 8, 32, 1, gc, 0.62, 0);
    let col = match RefractionClass::of(ev.refraction_d) {
        RefractionClass::Emmetropic => Rgb::new(79.0, 209.0, 197.0),
        RefractionClass::Myopic => Rgb::new(255.0, 184.0, 107.0),
        RefractionClass::Hyperopic => Rgb::new(196.0, 161.0, 255.0),
    };
    cv.text(&focus_caption(ev), 20, 16, 2, col, 1.0, 0);

    // vignette
    let (dw, dh) = (cv.w, cv.h);
    let k = cv.s as f32;
    for y in 0..dh {
        for x in 0..dw {
            let dx = (x as f32 / k - w / 2.0) / (w * 0.72);
            let dy = (y as f32 / k - h / 2.0) / (h * 0.78);
            let d = (dx * dx + dy * dy).sqrt();
            let v = 1.0 - 0.34 * ((d - 0.55) / 0.45).clamp(0.0, 1.0).powi(2);
            let i = ((y * dw + x) * 4) as usize;
            cv.px[i] = (f32::from(cv.px[i]) * v) as u8;
            cv.px[i + 1] = (f32::from(cv.px[i + 1]) * v) as u8;
            cv.px[i + 2] = (f32::from(cv.px[i + 2]) * v) as u8;
        }
    }
    cv
}

pub fn make_snellen_base() -> Vec<u8> {
    let mut cv = Canvas::new_scaled(BLUR_W, BLUR_H, [244, 239, 226], 2);
    cv.fill_rect(0, 0, BLUR_W as i32, BLUR_H as i32, Rgb::new(244.0, 239.0, 226.0), 1.0);
    cv.text("DISTANCE ACUITY TARGET", BLUR_W as i32 / 2, 12, 2, Rgb::new(19.0, 22.0, 28.0), 0.98, 1);
    let rows: [(&str, i32); 7] = [
        ("E", 5),
        ("F P", 4),
        ("T O Z", 3),
        ("L P E D", 2),
        ("P E C F D", 2),
        ("E D F C Z P", 1),
        ("F E L O P Z D", 1),
    ];
    let mut y = 48;
    for (letters, scale) in rows {
        cv.text(letters, BLUR_W as i32 / 2, y, scale, Rgb::new(17.0, 20.0, 26.0), 0.98, 1);
        y += 7 * scale + 13;
    }
    cv.text("20/200 TO 20/40", BLUR_W as i32 / 2, BLUR_H as i32 - 14, 1, Rgb::new(65.0, 70.0, 78.0), 0.6, 1);
    cv.px
}

fn box_blur(src: &[u8], w: usize, h: usize, radius: usize) -> Vec<u8> {
    let r = radius.min(w.min(h).saturating_sub(1) / 2);
    if r == 0 {
        return src.to_vec();
    }
    let mut tmp = vec![0_u8; w * h * 4];
    let mut out = vec![0_u8; w * h * 4];
    let win = (2 * r + 1) as f32;
    for y in 0..h {
        for c in 0..3 {
            let at = |x: usize| f32::from(src[(y * w + x.min(w - 1)) * 4 + c]);
            let mut sum = 0.0_f32;
            for k in 0..=2 * r {
                let x = k as isize - r as isize;
                sum += at(x.clamp(0, (w - 1) as isize) as usize);
            }
            for x in 0..w {
                tmp[(y * w + x) * 4 + c] = (sum / win).round().clamp(0.0, 255.0) as u8;
                let add = (x + r + 1).min(w - 1);
                let rem = x.saturating_sub(r);
                sum += at(add) - at(rem);
            }
        }
        for x in 0..w {
            tmp[(y * w + x) * 4 + 3] = 255;
        }
    }
    for x in 0..w {
        for c in 0..3 {
            let at = |y: usize| f32::from(tmp[(y.min(h - 1) * w + x) * 4 + c]);
            let mut sum = 0.0_f32;
            for k in 0..=2 * r {
                let y = k as isize - r as isize;
                sum += at(y.clamp(0, (h - 1) as isize) as usize);
            }
            for y in 0..h {
                out[(y * w + x) * 4 + c] = (sum / win).round().clamp(0.0, 255.0) as u8;
                let add = (y + r + 1).min(h - 1);
                let rem = y.saturating_sub(r);
                sum += at(add) - at(rem);
            }
        }
        for y in 0..h {
            out[(y * w + x) * 4 + 3] = 255;
        }
    }
    out
}

/// Chart pixels per arcminute: the top letter is 70 px tall and is the 20/200 line (50′).
const CHART_PX_PER_ARCMIN: f64 = 70.0 / 50.0;

/// Radius of the first box pass (the second is ¾ of it) that spreads light as widely as a uniform
/// disc `blur_arcmin` across: both have a variance of diameter² / 16.
fn blur_box_radius(blur_arcmin: f64) -> f64 {
    0.3464 * blur_arcmin * CHART_PX_PER_ARCMIN
}

pub fn render_blur_preview(base_snellen: &[u8], ev: &OpticsEvaluation) -> Canvas {
    let (bw, bh) = (BLUR_W * 2, BLUR_H * 2);
    let r = blur_box_radius(ev.blur_arcmin).round() as usize;
    let blurred = if r >= 1 {
        let once = box_blur(base_snellen, bw, bh, r);
        box_blur(&once, bw, bh, (r * 3) / 4)
    } else {
        base_snellen.to_vec()
    };
    let mut out = blurred;
    // subtle vignette + border
    for y in 0..bh as i32 {
        for x in 0..bw as i32 {
            let dx = (x as f32 - bw as f32 / 2.0) / (bw as f32 / 2.0);
            let dy = (y as f32 - bh as f32 / 2.0) / (bh as f32 / 2.0);
            let d = (dx * dx + dy * dy).sqrt();
            let v = 1.0 - 0.16 * ((d - 0.55) / 0.45).clamp(0.0, 1.0).powi(2);
            let i = ((y * bw as i32 + x) * 4) as usize;
            out[i] = (f32::from(out[i]) * v) as u8;
            out[i + 1] = (f32::from(out[i + 1]) * v) as u8;
            out[i + 2] = (f32::from(out[i + 2]) * v) as u8;
        }
    }
    Canvas { w: bw as i32, h: bh as i32, px: out, s: 2 }
}

/* -------------------------------------------------------------------------- */
/* Flash-pathophysiology simulation (Flashes tab)                             */
/* -------------------------------------------------------------------------- */

pub const FLASH_W: usize = 600;
pub const FLASH_H: usize = 272;
pub const FLASH_VIEW_W: usize = 380;
pub const FLASH_VIEW_H: usize = 232;

fn c8(r: u8, g: u8, b: u8) -> Rgb {
    Rgb(f32::from(r), f32::from(g), f32::from(b))
}

/// Point at fraction `u` (0..1) along a polyline (by arc length).
fn poly_at(pts: &[(f32, f32)], u: f32) -> (f32, f32) {
    let mut total = 0.0;
    for w in pts.windows(2) {
        total += (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1);
    }
    let mut target = u.clamp(0.0, 1.0) * total;
    for w in pts.windows(2) {
        let l = (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1);
        if target <= l || l <= 1e-4 {
            let k = if l > 1e-4 { target / l } else { 0.0 };
            return (w[0].0 + (w[1].0 - w[0].0) * k, w[0].1 + (w[1].1 - w[0].1) * k);
        }
        target -= l;
    }
    *pts.last().unwrap_or(&(0.0, 0.0))
}

fn poly_line(cv: &mut Canvas, pts: &[(f32, f32)], c: Rgb, width: f32, a: f32) {
    for w in pts.windows(2) {
        cv.line(w[0].0, w[0].1, w[1].0, w[1].1, c, width, a);
    }
}

/// Anatomically routed visual-pathway circuit (schematic, viewed from above, patient's right side
/// up, anterior on the left). Each retina is split into a temporal (lateral) and nasal (medial)
/// half: nasal fibres cross in the chiasm, temporal fibres do not, so a signal born in one
/// hemiretina reaches exactly one LGN and one V1. Spikes travel eye → nerve → chiasm → tract →
/// LGN → optic radiation (Meyer's loop for the lower bundle) → V1. Retinal mechanisms inject the
/// false signal in the retina; cortical spreading depression starts in V1 itself and sends
/// nothing from the eye; an occipital TIA silences V1 so normal input finds no cortex.
/// Output is a 600x272 logical canvas rendered at 2x.
pub fn render_flash_circuit(mech: usize, t: f32) -> Canvas {
    let w = FLASH_W as i32;
    let h = FLASH_H as i32;
    let mut cv = Canvas::new_scaled(FLASH_W, FLASH_H, [11, 16, 24], 2);
    cv.vgrad(0, 0, w, h, c8(14, 21, 31), c8(8, 12, 19));
    let t = t.clamp(0.0, 1.0);
    let info = oculum_core::flash_mechanism(mech);
    let accent = match info.domain {
        oculum_core::DdxDomain::BloodVascular => c8(236, 96, 78),
        oculum_core::DdxDomain::CorticalMechanical => c8(168, 128, 250),
        _ => c8(90, 180, 230),
    };
    let gold = c8(255, 206, 120);
    let label = c8(150, 166, 184);
    let dim = c8(86, 100, 118);
    let temporal_c = c8(96, 170, 224);
    let nasal_c = c8(232, 160, 84);

    // Envelope (0..1) of the abnormal signal over the phase.
    let env = match info.id {
        "vasospasm" => oculum_vision::vasospasm_envelope(f64::from(t), 1.0) as f32,
        "vitreoretinal" => {
            // Brief mechanical burst (traction pulls, photoreceptors fire for ~0.1-0.3 s).
            let k = (t * 3.0).fract();
            if k < 0.12 { 1.0 } else { (1.0 - (k - 0.12) / 0.2).clamp(0.0, 1.0) }
        }
        _ => 1.0,
    };

    // ---------- layout ----------
    let od = (74.0_f32, 82.0_f32);
    let os = (74.0_f32, 190.0_f32);
    let er = 30.0_f32;
    let chiasm = (196.0_f32, 136.0_f32);
    let lgn_r = (300.0_f32, 92.0_f32);
    let lgn_l = (300.0_f32, 180.0_f32);
    let v1_r = (532.0_f32, 86.0_f32);
    let v1_l = (532.0_f32, 186.0_f32);

    cv.text("HOW A FLASH IS BORN", 14, 8, 2, c8(226, 234, 242), 1.0, 0);
    cv.text(info.short, 14, 26, 1, accent, 1.0, 0);
    cv.text("SCHEMATIC FROM ABOVE · PATIENT'S RIGHT SIDE UP", w - 12, 10, 1, dim, 0.9, 2);

    // ---------- eyes with hemiretinas ----------
    for (eye, name, lateral_up) in [(od, "OD RIGHT EYE", true), (os, "OS LEFT EYE", false)] {
        cv.circle(eye.0, eye.1, er + 3.0, c8(34, 46, 60), 0.9);
        cv.circle(eye.0, eye.1, er, c8(222, 214, 200), 1.0);
        cv.circle(eye.0, eye.1, er - 4.0, c8(150, 60, 44), 0.95);
        // Cornea / lens at the front (left).
        cv.circle(eye.0 - er + 3.0, eye.1, 9.0, c8(170, 205, 225), 0.85);
        cv.circle(eye.0 - er + 12.0, eye.1, 6.0, c8(200, 220, 235), 0.7);
        // Posterior retina arc: temporal half (lateral) and nasal half (medial, toward midline).
        for k in 0..28 {
            let a = -1.25 + 2.5 * k as f32 / 27.0;
            let x = eye.0 + (er - 3.5) * a.cos();
            let y = eye.1 + (er - 3.5) * a.sin();
            let is_upper = a < 0.0;
            let temporal = if lateral_up { is_upper } else { !is_upper };
            cv.circle(x, y, 2.2, if temporal { temporal_c } else { nasal_c }, 0.95);
        }
        cv.text(name, (eye.0 - 30.0) as i32, (eye.1 + if lateral_up { -er - 14.0 } else { er + 6.0 }) as i32, 1, label, 0.95, 0);
    }
    cv.text("TEMPORAL HALF", (od.0 + er + 6.0) as i32, (od.1 - er + 2.0) as i32, 1, temporal_c, 0.9, 0);
    cv.text("NASAL HALF", (od.0 + er + 6.0) as i32, (od.1 + er - 12.0) as i32, 1, nasal_c, 0.9, 0);

    // ---------- fibre routes ----------
    let nerve_out = |eye: (f32, f32)| (eye.0 + er + 2.0, eye.1);
    let od_out = nerve_out(od);
    let os_out = nerve_out(os);
    let tract_r = (250.0_f32, 112.0_f32);
    let tract_l = (250.0_f32, 160.0_f32);
    // Optic radiations: a direct (parietal) bundle to V1 and Meyer's loop, which swings forward
    // into the temporal lobe and carries the SUPERIOR visual field (inferior retina).
    let rad_r_direct = [(lgn_r.0 + 8.0, lgn_r.1 - 4.0), (400.0, 60.0), (480.0, 66.0), (v1_r.0 - 22.0, v1_r.1 - 6.0)];
    let rad_r_meyer = [(lgn_r.0 + 6.0, lgn_r.1 + 4.0), (282.0, 124.0), (360.0, 120.0), (460.0, 108.0), (v1_r.0 - 22.0, v1_r.1 + 8.0)];
    let rad_l_meyer = [(lgn_l.0 + 6.0, lgn_l.1 - 4.0), (282.0, 148.0), (360.0, 152.0), (460.0, 164.0), (v1_l.0 - 22.0, v1_l.1 - 8.0)];
    let rad_l_direct = [(lgn_l.0 + 8.0, lgn_l.1 + 4.0), (400.0, 212.0), (480.0, 206.0), (v1_l.0 - 22.0, v1_l.1 + 6.0)];
    let fibre = c8(120, 112, 98);
    // Nerves (two bundles each), chiasm crossing, tracts.
    poly_line(&mut cv, &[od_out, (150.0, 112.0), chiasm, tract_r, lgn_r], temporal_c, 1.6, 0.55);
    poly_line(&mut cv, &[od_out, (150.0, 116.0), chiasm, tract_l, lgn_l], nasal_c, 1.6, 0.55);
    poly_line(&mut cv, &[os_out, (150.0, 160.0), chiasm, tract_l, lgn_l], temporal_c, 1.6, 0.55);
    poly_line(&mut cv, &[os_out, (150.0, 156.0), chiasm, tract_r, lgn_r], nasal_c, 1.6, 0.55);
    for r in [&rad_r_direct[..], &rad_r_meyer[..], &rad_l_meyer[..], &rad_l_direct[..]] {
        poly_line(&mut cv, r, fibre, 2.4, 0.75);
    }
    cv.circle(chiasm.0, chiasm.1, 6.0, c8(40, 54, 70), 1.0);
    cv.circle(chiasm.0, chiasm.1, 3.0, c8(200, 190, 170), 0.95);
    cv.text("OPTIC NERVES", 112, 132, 1, dim, 0.95, 0);
    cv.text("CHIASM", (chiasm.0 - 16.0) as i32, (chiasm.1 + 9.0) as i32, 1, label, 0.95, 0);
    cv.text("NASAL FIBRES CROSS", (chiasm.0 - 38.0) as i32, (chiasm.1 + 19.0) as i32, 1, nasal_c, 0.85, 0);
    cv.text("OPTIC TRACT", 214, 100, 1, dim, 0.95, 0);
    cv.text("MEYER'S LOOP", 300, 129, 1, dim, 0.95, 0);
    cv.text("OPTIC RADIATION", 380, 50, 1, dim, 0.95, 0);

    // LGN: 6 laminae (1,4,6 contralateral eye; 2,3,5 ipsilateral eye).
    for (lg, right) in [(lgn_r, true), (lgn_l, false)] {
        cv.circle(lg.0, lg.1, 13.0, c8(36, 48, 62), 1.0);
        for k in 0..6 {
            let rr = 4.0 + k as f32 * 1.5;
            let contra = matches!(k, 0 | 3 | 5);
            cv.circle(lg.0, lg.1 + 1.0, rr, if contra { nasal_c } else { temporal_c }, 0.20);
        }
        cv.text(if right { "R LGN" } else { "L LGN" }, (lg.0 - 14.0) as i32, (lg.1 + if right { -24.0 } else { 16.0 }) as i32, 1, label, 0.95, 0);
    }

    // V1 occipital poles with the calcarine fissure.
    let tia = info.id == "occipital-tia";
    let csd = info.id == "cortical-csd";
    for (v, right) in [(v1_r, true), (v1_l, false)] {
        let affected_l = !right && (tia || csd);
        cv.circle(v.0, v.1, 38.0, c8(36, 46, 60), 1.0);
        cv.circle(v.0, v.1, 35.0, c8(176, 120, 112), 0.95);
        cv.circle(v.0 + 4.0, v.1, 24.0, c8(150, 96, 92), 0.6);
        cv.line(v.0 - 30.0, v.1, v.0 + 32.0, v.1, c8(70, 40, 44), 2.0, 0.9);
        if affected_l && tia {
            cv.circle(v.0, v.1, 35.0, c8(30, 20, 26), 0.78 * env);
            cv.line(v.0 - 14.0, v.1 - 14.0, v.0 + 14.0, v.1 + 14.0, c8(255, 120, 100), 2.4, 0.9);
            cv.line(v.0 - 14.0, v.1 + 14.0, v.0 + 14.0, v.1 - 14.0, c8(255, 120, 100), 2.4, 0.9);
        }
        if affected_l && csd {
            // Spreading depression: a bright front followed by silent cortex that recovers in turn.
            // Both edges come from the field engine, on 83 mm of cortex drawn across the disc.
            let wave: Option<CorticalMark> = flash_frame(info.id, t).and_then(|f| f.cortex);
            let px = |mm: f64| (64.0 * mm / 83.0) as f32;
            let front = wave.map_or(0.0, |w| px(w.front_mm));
            let recovered = front - px(oculum_vision::AURA_RECOVERY_LAG_MIN * oculum_vision::AURA_SPEED_MM_PER_MIN);
            let start = px(oculum_vision::cortical_mm(3.0));
            for k in 0..70 {
                let x = -34.0 + k as f32;
                let along = 34.0 - x;
                let half = (34.0_f32 * 34.0 - x * x).max(0.0).sqrt();
                if along > start && along < front && along > recovered {
                    cv.line(v.0 + x, v.1 - half, v.0 + x, v.1 + half, c8(34, 24, 44), 1.0, 0.6);
                }
            }
            for k in 0..12 {
                let y = -33.0 + 6.0 * k as f32;
                let x = v.0 + 34.0 - front + if k % 2 == 0 { 2.5 } else { -2.5 };
                if (x - v.0).hypot(y) < 33.0 {
                    cv.glow(x, v.1 + y, 6.0, gold, 2.2, 0.85 * wave.map_or(0.0, |w| w.strength as f32));
                }
            }
        }
        cv.text(
            if right { "R V1 (CALCARINE) · LEFT FIELD" } else { "L V1 (CALCARINE) · RIGHT FIELD" },
            (v.0 + 36.0) as i32,
            (v.1 + if right { -50.0 } else { 42.0 }) as i32,
            1,
            label,
            0.95,
            2,
        );
    }

    // ---------- the active route and its spike train ----------
    let mut route: Vec<(f32, f32)> = Vec::new();
    // Second route (TIA): the other eye's fibres for the same half-field.
    let mut route2: Vec<(f32, f32)> = Vec::new();
    let mut src = (0.0, 0.0);
    let caption;
    match info.id {
        "vasospasm" => {
            // OD nasal hemiretina (ischaemic sector) -> crosses -> left LGN layers 1/4/6 -> left V1.
            src = (od.0 + (er - 3.5) * 0.85_f32.cos(), od.1 + (er - 3.5) * 0.85_f32.sin());
            route = vec![src, od_out, (150.0, 116.0), chiasm, tract_l, lgn_l];
            route.extend_from_slice(&rad_l_meyer);
            caption = "OD NASAL RETINA FIRES -> CROSSES -> LEFT V1 -> SHIMMER IN THE RIGHT EYE'S TEMPORAL FIELD";
        }
        "vitreoretinal" => {
            // Traction on OD NASAL peripheral retina -> crosses -> left LGN layers 1/4/6 -> left V1
            // -> brief flash in the TEMPORAL visual field (where PVD photopsias are usually seen).
            src = (od.0 + (er - 3.5) * 1.15_f32.cos(), od.1 + (er - 3.5) * 1.15_f32.sin());
            route = vec![src, od_out, (150.0, 116.0), chiasm, tract_l, lgn_l];
            // The arc is drawn in the upper field: inferior retina, so Meyer's loop.
            route.extend_from_slice(&rad_l_meyer);
            caption = "TRACTION ON OD NASAL PERIPHERAL RETINA -> CROSSES -> LEFT V1 -> FLASH IN THE TEMPORAL FIELD";
        }
        "cortical-csd" => {
            caption = "NOTHING COMES FROM THE EYES: THE WAVE STARTS IN LEFT V1 -> RIGHT HALF-FIELD OF BOTH EYES";
        }
        _ => {
            // Normal right-hemifield input (OD nasal + OS temporal) reaches a silent left V1.
            src = (od.0 + (er - 3.5) * 0.85_f32.cos(), od.1 + (er - 3.5) * 0.85_f32.sin());
            route = vec![src, od_out, (150.0, 116.0), chiasm, tract_l, lgn_l];
            route.extend_from_slice(&rad_l_meyer);
            // ... and OS temporal (uncrossed) fibres carry the same right half-field to the left LGN.
            let src2 = (os.0 + (er - 3.5) * 0.85_f32.cos(), os.1 + (er - 3.5) * 0.85_f32.sin());
            route2 = vec![src2, os_out, (150.0, 160.0), chiasm, tract_l, lgn_l];
            route2.extend_from_slice(&rad_l_meyer);
            caption = "BOTH EYES' RIGHT-FIELD INPUT ARRIVES BUT ISCHAEMIC LEFT V1 CANNOT RESPOND -> DARK RIGHT HALF-FIELD";
        }
    }
    if !route.is_empty() {
        let route_col = if tia { c8(120, 140, 160) } else { accent };
        poly_line(&mut cv, &route, route_col, 3.2, 0.35 + 0.6 * env);
        // Direction chevrons along the route.
        for k in 1..9 {
            let u = k as f32 / 9.0;
            let a = poly_at(&route, u - 0.01);
            let b = poly_at(&route, u + 0.01);
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let l = dx.hypot(dy).max(1e-3);
            let (nx, ny) = (dx / l, dy / l);
            let p = poly_at(&route, u);
            cv.line(p.0, p.1, p.0 - nx * 5.0 - ny * 3.5, p.1 - ny * 5.0 + nx * 3.5, route_col, 1.4, 0.8);
            cv.line(p.0, p.1, p.0 - nx * 5.0 + ny * 3.5, p.1 - ny * 5.0 - nx * 3.5, route_col, 1.4, 0.8);
        }
        // Spike train (action potentials) moving eye -> cortex. The animation is slowed: real
        // retina-to-V1 latency is ~60-80 ms.
        let n_sp = 7;
        for k in 0..n_sp {
            let u = ((t * 2.2) - k as f32 / n_sp as f32).rem_euclid(1.0);
            let stop = if tia { 0.83 } else { 1.0 };
            if u > stop {
                continue;
            }
            let p = poly_at(&route, u);
            cv.glow(p.0, p.1, 9.0, gold, 2.0, 0.9 * env);
            cv.circle(p.0, p.1, 2.2, c8(255, 245, 220), env);
        }
        if !route2.is_empty() {
            poly_line(&mut cv, &route2, route_col, 3.2, 0.35 + 0.6 * env);
            for k in 0..n_sp {
                let u = ((t * 2.2) - (k as f32 + 0.5) / n_sp as f32).rem_euclid(1.0);
                if u > 0.83 {
                    continue;
                }
                let p = poly_at(&route2, u);
                cv.glow(p.0, p.1, 9.0, gold, 2.0, 0.9 * env);
                cv.circle(p.0, p.1, 2.2, c8(255, 245, 220), env);
            }
        }
        // Generator site glow.
        if !tia {
            cv.glow(src.0, src.1, 16.0 + 4.0 * (t * 20.0).sin().abs(), gold, 1.8, 0.9 * env);
        }
    }
    if info.id == "vasospasm" {
        // The constricted branch artery feeding the sector.
        cv.line(od.0 - 4.0, od.1 + 2.0, od.0 + 18.0, od.1 + 16.0, c8(120, 30, 26), 2.6, 0.9);
        cv.text("BRANCH ARTERY SPASM", 8, (od.1 + er + 8.0) as i32, 1, gold, 0.9 * env.max(0.3), 0);
    }

    // ---------- captions ----------
    cv.text(caption, 14, h - 30, 1, if tia { c8(200, 210, 220) } else { accent }, 0.95, 0);
    let physics = match info.id {
        "cortical-csd" => "CSD FRONT ~3 MM/MIN ACROSS V1 -> AURA MARCHES OUTWARD OVER ~20-30 MIN, THEN FADES",
        "vitreoretinal" => "MECHANICAL DEPOLARISATION OF PHOTORECEPTORS -> BRIEF ARC, SAME SPOT, OFTEN WITH EYE MOVEMENT",
        "occipital-tia" => "NO POSITIVE SIGNAL: LOSS FROM THE START, MINUTES, RESPECTS THE VERTICAL MIDLINE IN BOTH EYES",
        _ => "RETINA -> V1 ~60-80 MS · AXONS 1-2 M/S IN RETINA, 10-20 M/S IN NERVE · SHOWN SLOWED",
    };
    cv.text(physics, 14, h - 16, 1, dim, 0.95, 0);
    cv.text(&format!("PHASE {:02}", (t * 100.0) as i32), w - 12, 26, 1, dim, 0.95, 2);
    cv
}

/// Real seconds the Flashes tab takes for one pass.
pub const FLASH_SECONDS: f64 = 8.7;

/// The field engine's version of a flash mechanism at phase `t`, in otherwise normal fields.
/// `None` for vitreoretinal traction, which has no field model.
fn flash_frame(mechanism: &str, t: f32) -> Option<ScenarioFrame> {
    let (id, aura_mode, seconds) = match mechanism {
        "vasospasm" => (ScenarioId::Vasospasm, AuraMode::Aura, 600.0),
        "cortical-csd" => (ScenarioId::MigraineAura, AuraMode::Aura, 1800.0),
        "occipital-tia" => (ScenarioId::MigraineAura, AuraMode::Tia, 1800.0),
        _ => return None,
    };
    let options = ScenarioFrameOptions { aura_mode, ..Default::default() };
    let mut frame = frame_for_scenario(id, f64::from(t) * seconds, &options);
    // The aura scenarios carry the patient's fixed scotomas; this tab explains one mechanism alone.
    frame.od.scotomas.clear();
    frame.os.scotomas.clear();
    Some(frame.with_shimmer(f64::from(t) * FLASH_SECONDS))
}

const PANEL_W: f32 = 162.0;
const PANEL_H: f32 = 150.0;
const PANEL_TOP: f32 = 40.0;
const PANEL_X: [f32; 2] = [14.0, 204.0];

/// Half width of the field shown for a mechanism, in degrees.
fn flash_half_width(mechanism: &str) -> f32 {
    if mechanism == "vasospasm" { 20.0 } else { 60.0 }
}

/// What the patient sees with each eye, OD and OS side by side.
pub fn render_flash_view(mech: usize, t: f32) -> Canvas {
    let w = FLASH_VIEW_W as i32;
    let h = FLASH_VIEW_H as i32;
    let mut cv = Canvas::new_scaled(FLASH_VIEW_W, FLASH_VIEW_H, [11, 16, 23], 2);
    cv.vgrad(0, 0, w, h, c8(15, 22, 31), c8(9, 14, 21));
    let info = oculum_core::flash_mechanism(mech);
    let t = t.clamp(0.0, 1.0);
    let gold = c8(255, 205, 114);
    let ink = c8(7, 10, 16);
    let half = flash_half_width(info.id);
    let frame = flash_frame(info.id, t);
    // Traction is felt as one brief arc.
    let arc = if info.id == "vitreoretinal" { (1.0 - (t / 0.38).clamp(0.0, 1.0)).powi(2) } else { 0.0 };
    cv.text(&format!("WHAT THE PATIENT SEES · ±{half:.0}°"), 14, 12, 1, c8(220, 230, 240), 0.95, 0);
    let (mut lost, mut lit) = (0.0_f32, arc);
    for (idx, x) in PANEL_X.into_iter().enumerate() {
        let eye = [MonocularEye::OD, MonocularEye::OS][idx];
        let label = ["OD · RIGHT EYE", "OS · LEFT EYE"][idx];
        cv.text(label, x as i32, 28, 1, c8(132, 148, 165), 0.95, 0);
        cv.fill_rect(x as i32, PANEL_TOP as i32, PANEL_W as i32, PANEL_H as i32, c8(74, 90, 108), 1.0);
        cv.fill_rect(x as i32 + 3, PANEL_TOP as i32 + 3, PANEL_W as i32 - 6, PANEL_H as i32 - 6, c8(231, 220, 198), 1.0);
        let (cx, cy) = (x + PANEL_W * 0.5, PANEL_TOP + PANEL_H * 0.5);
        for g in 1..6 {
            let gx = x + 3.0 + (PANEL_W - 6.0) * g as f32 / 6.0;
            let gy = PANEL_TOP + 3.0 + (PANEL_H - 6.0) * g as f32 / 6.0;
            cv.line(gx, PANEL_TOP + 3.0, gx, PANEL_TOP + PANEL_H - 3.0, c8(193, 181, 158), 1.0, 0.55);
            cv.line(x + 3.0, gy, x + PANEL_W - 3.0, gy, c8(193, 181, 158), 1.0, 0.55);
        }
        cv.line(cx, PANEL_TOP + 3.0, cx, PANEL_TOP + PANEL_H - 3.0, c8(96, 88, 76), 1.5, 0.8);
        cv.line(x + 3.0, cy, x + PANEL_W - 3.0, cy, c8(96, 88, 76), 1.5, 0.8);

        // The field itself, sampled every second logical pixel and interpolated.
        let normal = FieldModel::empty("normal", eye, 2026.0);
        let model = frame.as_ref().map_or(&normal, |f| if idx == 0 { &f.od } else { &f.os });
        let seconds = frame.as_ref().map_or(0.0, |f| f.t);
        let deg = f64::from(2.0 * half / (PANEL_W - 6.0));
        let (nx, ny) = (((PANEL_W - 6.0) / 2.0) as usize + 1, ((PANEL_H - 6.0) / 2.0) as usize + 1);
        let grid: Vec<(f32, f32)> = (0..nx * ny)
            .map(|i| {
                let px = f64::from(x + 3.0 - cx) + 2.0 * (i % nx) as f64;
                let py = f64::from(cy - PANEL_TOP - 3.0) - 2.0 * (i / nx) as f64;
                let s = evaluate_field(model, px * deg, py * deg, seconds);
                (s.transmission as f32, s.glow as f32)
            })
            .collect();
        for py in 0..(ny - 1) * 4 {
            for px in 0..(nx - 1) * 4 {
                let (gx, gy) = ((px as f32 + 0.5) / 4.0, (py as f32 + 0.5) / 4.0);
                let (i, fx, fy) = (gy as usize * nx + gx as usize, gx.fract(), gy.fract());
                let mix = |a: (f32, f32), b: (f32, f32), t: f32| (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
                let (seen, glow) = mix(mix(grid[i], grid[i + 1], fx), mix(grid[i + nx], grid[i + nx + 1], fx), fy);
                let (dx, dy) = ((x as i32 + 3) * 2 + px as i32, (PANEL_TOP as i32 + 3) * 2 + py as i32);
                cv.blend(dx, dy, ink, 0.92 * (1.0 - seen));
                cv.blend(dx, dy, c8(255, 236, 176), (0.75 * glow).min(0.95));
            }
        }
        let blind = oculum_vision::blind_spot_for(eye);
        for (i, &(seen, glow)) in grid.iter().enumerate() {
            let px = f64::from(x + 3.0 - cx) + 2.0 * (i % nx) as f64;
            let py = f64::from(cy - PANEL_TOP - 3.0) - 2.0 * (i / nx) as f64;
            if (px * deg - blind.x).hypot(py * deg - blind.y) > 6.0 {
                lost = lost.max(1.0 - seen);
            }
            lit = lit.max(glow);
        }
        cv.line(cx - 4.0, cy, cx + 4.0, cy, c8(200, 70, 58), 1.6, 0.9);
        cv.line(cx, cy - 4.0, cx, cy + 4.0, c8(200, 70, 58), 1.6, 0.9);
        if idx == 0 && arc > 0.02 {
            // A curved streak along the upper outer edge, outlined so that it shows on the pale page.
            let at = |k: usize| {
                let a = 0.15 + 0.06 * k as f32;
                (cx + 0.43 * PANEL_W * a.cos(), cy - 0.43 * PANEL_H * a.sin())
            };
            for (colour, width) in [(c8(150, 92, 20), 5.0), (c8(255, 244, 205), 2.4)] {
                for k in 0..14 {
                    let (p, q) = (at(k), at(k + 1));
                    cv.line(p.0, p.1, q.0, q.1, colour, width, arc.sqrt());
                }
            }
        }
    }
    let phase = |on: &str, off: &str| if lost > 0.1 || lit > 0.1 { on.to_string() } else { off.to_string() };
    let footer = match info.id {
        "vasospasm" if t > 0.86 => "ONE EYE · A TINY DOT MAY REMAIN".to_string(),
        "vasospasm" => format!("ONE EYE · SHIMMER AROUND A DARK PATCH · {}", phase("ACTIVE", "NOT YET")),
        "cortical-csd" => format!("BOTH EYES · RIGHT HALF · {}", phase("SPREADING", "CLEAR")),
        "vitreoretinal" => format!("ONE EYE · ARC AT THE EDGE · {}", phase("BRIEF", "GONE")),
        _ => "BOTH EYES · RIGHT HALF MISSING · NO SHIMMER".to_string(),
    };
    cv.text(&footer, 14, h - 16, 1, c8(170, 184, 200), 0.95, 0);
    cv.fill_rect(14, h - 6, w - 28, 2, c8(35, 47, 61), 1.0);
    cv.fill_rect(14, h - 6, ((w - 28) as f32 * t) as i32, 2, c8(6, 150, 215), 1.0);
    cv
}

#[cfg(test)]
mod tests;
