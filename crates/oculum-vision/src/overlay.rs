//! What the 3D eye shows of a scenario, derived from the same field models as the maps. Nothing
//! here has positions of its own: every mark is a defect of the [`FieldModel`], moved to the retina
//! it comes from.

use crate::field::{
    VASOSPASM_DEPTH, appear_factor, field_to_fundus, growth_factor, vasospasm_envelope, vasospasm_residual,
};
use crate::types::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MarkShape {
    /// Semi-axes in mm, `angle` = tilt of the first axis.
    Ellipse { a: f64, b: f64, angle_deg: f64 },
    /// Radii in mm.
    Ring { inner: f64, outer: f64 },
    /// Wedge from the centre, counter-clockwise from `start_deg`.
    Sector { radius: f64, start_deg: f64, span_deg: f64 },
}

/// How damaged retina looks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarkTone {
    /// Old loss: a dark, pigmented scar.
    Scar,
    /// Acute ischaemia: pale, swollen inner retina.
    Pale,
    /// Inflamed or infected retina: creamy white.
    Inflamed,
    /// Thinned pigment epithelium: grey.
    Atrophic,
}

/// One patch of affected retina. Positions are mm along the retina from the fovea: x temporal,
/// y superior, in either eye.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RetinalMark {
    pub centre: Vec2,
    pub shape: MarkShape,
    pub tone: MarkTone,
    /// Depth of the field defect it causes, 0..1.
    pub strength: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RetinalArtery {
    SuperiorTemporal,
    InferiorTemporal,
    SuperiorNasal,
    InferiorNasal,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VesselState {
    Narrowed,
    Blocked,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VesselMark {
    pub artery: RetinalArtery,
    pub state: VesselState,
    pub strength: f64,
}

/// Visual cortex of one hemisphere.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CorticalMark {
    /// Hemisphere, opposite to the affected half-field.
    pub hemisphere: Side,
    pub mode: AuraMode,
    /// Position of the aura's front on V1, mm from the foveal representation.
    pub front_mm: f64,
    /// Visibility of the front; for ischaemia, the depth of the loss.
    pub strength: f64,
}

/// Marks on one eye.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EyeOverlay {
    pub marks: Vec<RetinalMark>,
    pub vessel: Option<VesselMark>,
    /// Vitreous haze, 0..1.
    pub haze: f64,
}

fn tone(kind: Option<LesionKind>) -> MarkTone {
    match kind {
        Some(LesionKind::Ischemic) => MarkTone::Pale,
        Some(LesionKind::Inflammatory | LesionKind::Exudative) => MarkTone::Inflamed,
        Some(LesionKind::Pressure | LesionKind::Atrophic) => MarkTone::Atrophic,
        Some(LesionKind::Dead) | None => MarkTone::Scar,
    }
}

/// Marks fainter than this would not be seen.
const FAINTEST: f64 = 0.02;

/// Every retinal defect of `model` at episode time `t_sec`, on the retina.
pub fn retinal_marks(model: &FieldModel, t_sec: f64) -> Vec<RetinalMark> {
    let eye = model.eye;
    let mm = |deg: f64| deg / RETINAL_FIELD_DEG_PER_MM;
    // Field → fundus turns the picture by 180° in the right eye and flips it top to bottom in the left.
    let turn = |deg: f64| match eye {
        MonocularEye::OD => deg + 180.0,
        MonocularEye::OS => -deg,
    };
    let ellipse = |centre: Vec2, rx: f64, ry: f64, rotation: f64, tone: MarkTone, strength: f64| RetinalMark {
        centre: field_to_fundus(eye, centre.x, centre.y),
        shape: MarkShape::Ellipse { a: mm(rx), b: mm(ry), angle_deg: turn(rotation).rem_euclid(180.0) },
        tone,
        strength,
    };
    let mut marks: Vec<RetinalMark> = Vec::new();
    for s in &model.sectors {
        let start = match eye {
            MonocularEye::OD => turn(s.start_deg),
            MonocularEye::OS => turn(s.start_deg + s.span_deg()),
        };
        marks.push(RetinalMark {
            centre: field_to_fundus(eye, s.apex.x, s.apex.y),
            shape: MarkShape::Sector {
                radius: mm(s.radius),
                start_deg: start.rem_euclid(360.0),
                span_deg: s.span_deg(),
            },
            tone: tone(s.kind),
            strength: s.depth,
        });
    }
    for r in &model.rings {
        marks.push(RetinalMark {
            centre: field_to_fundus(eye, r.center.x, r.center.y),
            shape: MarkShape::Ring { inner: mm(r.inner_radius), outer: mm(r.outer_radius) },
            tone: tone(r.kind),
            strength: r.depth,
        });
    }
    for s in &model.scotomas {
        let grow = growth_factor(s, model.year);
        let strength = s.depth * appear_factor(s, model.year);
        marks.push(ellipse(s.center, s.rx * grow, s.ry * grow, s.rotation_deg, tone(s.kind), strength));
    }
    if let Some(v) = &model.vasospasm {
        let env = vasospasm_envelope(t_sec, v.duration_sec);
        marks.push(ellipse(v.center, v.rx, v.ry, 0.0, MarkTone::Pale, VASOSPASM_DEPTH * env));
        if v.leaves_permanent {
            let r = v.residual_radius_deg.unwrap_or(0.75);
            let depth = v.residual_depth.unwrap_or(0.88) * vasospasm_residual(t_sec, v.duration_sec);
            marks.push(ellipse(v.center, r, r, 0.0, MarkTone::Scar, depth));
        }
    }
    marks.retain(|m| m.strength > FAINTEST);
    marks
}

pub const OVERLAY_WORDS: usize = 28;
/// Bits stored in one uniform float.
const WORD_BITS: usize = 30;
const HEADER_BITS: usize = 5 + 4 + 5 + 4;
const MARK_BITS: usize = 2 + 2 + 10 + 10 + 7 + 7 + 7 + 5;
pub const MAX_MARKS: usize = (OVERLAY_WORDS * WORD_BITS - HEADER_BITS) / MARK_BITS;
/// Positions run from −12.8 to 12.775 mm, sizes on a square-root scale up to 20 mm.
const POSITION_STEP_MM: f64 = 0.025;
const SIZE_MAX_MM: f64 = 20.0;

/// Bit stream over floats that are always finite and normal: bits 30 and 29 are fixed to 0 and 1, so
/// no copy between worker, JavaScript and GPU can change them.
#[derive(Default)]
struct Bits {
    words: [u32; OVERLAY_WORDS],
    at: usize,
}

impl Bits {
    fn put(&mut self, value: f64, count: usize) {
        let value = value.round().clamp(0.0, ((1_u32 << count) - 1) as f64) as u32;
        for bit in 0..count {
            self.words[self.at / WORD_BITS] |= (value >> bit & 1) << (self.at % WORD_BITS);
            self.at += 1;
        }
    }

    fn take(&mut self, count: usize) -> f64 {
        let value = (0..count).fold(0, |v, bit| {
            let at = self.at + bit;
            v | (self.words[at / WORD_BITS] >> (at % WORD_BITS) & 1) << bit
        });
        self.at += count;
        f64::from(value)
    }
}

fn size_code(mm: f64) -> f64 {
    (mm / SIZE_MAX_MM).max(0.0).sqrt() * 127.0
}

fn size_mm(code: f64) -> f64 {
    (code / 127.0).powi(2) * SIZE_MAX_MM
}

impl EyeOverlay {
    /// Packed for the eye shader, which reads the same fields in the same order
    /// (`oc_overlay_*` in `eye/model.wgsl`). Beyond [`MAX_MARKS`] the faintest marks are dropped.
    pub fn pack(&self) -> [f32; OVERLAY_WORDS] {
        let mut marks: Vec<&RetinalMark> = self.marks.iter().collect();
        if marks.len() > MAX_MARKS {
            marks.sort_by(|a, b| b.strength.total_cmp(&a.strength));
            marks.truncate(MAX_MARKS);
        }
        let mut bits = Bits::default();
        bits.put(marks.len() as f64, 5);
        // 0 none, 1..4 narrowed, 5..8 blocked.
        let vessel = self.vessel.map_or(0, |v| 1 + v.artery as u32 + 4 * v.state as u32);
        bits.put(f64::from(vessel), 4);
        bits.put(self.vessel.map_or(0.0, |v| 31.0 * v.strength), 5);
        bits.put(15.0 * self.haze, 4);
        for m in marks {
            let (shape, a, b, angle) = match m.shape {
                MarkShape::Ellipse { a, b, angle_deg } => (0.0, size_code(a), size_code(b), angle_deg / 180.0),
                MarkShape::Ring { inner, outer } => (1.0, size_code(inner), size_code(outer), 0.0),
                MarkShape::Sector { radius, start_deg, span_deg } => {
                    (2.0, size_code(radius), span_deg / 360.0 * 127.0, start_deg / 360.0)
                }
            };
            bits.put(shape, 2);
            bits.put(f64::from(m.tone as u32), 2);
            bits.put(m.centre.x / POSITION_STEP_MM + 512.0, 10);
            bits.put(m.centre.y / POSITION_STEP_MM + 512.0, 10);
            bits.put(a, 7);
            bits.put(b, 7);
            bits.put((angle * 128.0).round().rem_euclid(128.0), 7);
            bits.put(31.0 * m.strength, 5);
        }
        bits.words.map(|w| f32::from_bits((w & 0x1fff_ffff) | 0x2000_0000 | (w >> 29) << 31))
    }

    /// The overlay a renderer reads back: [`EyeOverlay::pack`] and its rounding undone.
    pub fn unpack(words: &[f32; OVERLAY_WORDS]) -> Self {
        let mut bits = Bits { words: words.map(|w| (w.to_bits() & 0x1fff_ffff) | (w.to_bits() >> 31) << 29), at: 0 };
        let count = bits.take(5) as usize;
        let vessel = bits.take(4) as u32;
        let strength = bits.take(5) / 31.0;
        let haze = bits.take(4) / 15.0;
        let vessel = vessel.checked_sub(1).map(|code| VesselMark {
            artery: [
                RetinalArtery::SuperiorTemporal,
                RetinalArtery::InferiorTemporal,
                RetinalArtery::SuperiorNasal,
                RetinalArtery::InferiorNasal,
            ][(code % 4) as usize],
            state: if code < 4 { VesselState::Narrowed } else { VesselState::Blocked },
            strength,
        });
        let marks = (0..count)
            .map(|_| {
                let shape = bits.take(2) as u32;
                let tone = [MarkTone::Scar, MarkTone::Pale, MarkTone::Inflamed, MarkTone::Atrophic][bits.take(2) as usize];
                let centre = Vec2::new((bits.take(10) - 512.0) * POSITION_STEP_MM, (bits.take(10) - 512.0) * POSITION_STEP_MM);
                let [a, b, angle] = [bits.take(7), bits.take(7), bits.take(7) / 128.0];
                let shape = match shape {
                    0 => MarkShape::Ellipse { a: size_mm(a), b: size_mm(b), angle_deg: 180.0 * angle },
                    1 => MarkShape::Ring { inner: size_mm(a), outer: size_mm(b) },
                    _ => MarkShape::Sector { radius: size_mm(a), start_deg: 360.0 * angle, span_deg: b / 127.0 * 360.0 },
                };
                RetinalMark { centre, shape, tone, strength: bits.take(5) / 31.0 }
            })
            .collect();
        Self { marks, vessel, haze }
    }
}
