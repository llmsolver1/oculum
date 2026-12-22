use crate::smooth;

/// Quiet breathing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Breath {
    pub rate_per_minute: f64,
    /// Air moved per breath.
    pub tidal_ml: f64,
    /// Share of the breath spent breathing in.
    pub inspiration: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BreathState {
    /// 0..1 from the start of breathing in.
    pub phase: f64,
    /// Air above the resting volume of the lungs.
    pub inspired_ml: f64,
    /// Fill of the breath, 0..1: drives chest, diaphragm and alveoli.
    pub fullness: f64,
    /// Air flow, ml/s: positive into the lungs.
    pub flow_ml_s: f64,
}

impl Breath {
    /// Tidal volume 500 ml: OpenStax, Anatomy & Physiology 2e, section 22.3. Breathing out takes about
    /// one and a half times as long as breathing in.
    pub const RESTING: Self =
        Self { rate_per_minute: crate::BREATHS_PER_MINUTE, tidal_ml: 500.0, inspiration: 0.4 };

    pub fn period_s(&self) -> f64 {
        60.0 / self.rate_per_minute
    }

    pub fn at(&self, seconds: f64) -> BreathState {
        let phase = (seconds / self.period_s()).rem_euclid(1.0);
        let (part, share, sign) = if phase < self.inspiration {
            (phase / self.inspiration, self.inspiration, 1.0)
        } else {
            ((phase - self.inspiration) / (1.0 - self.inspiration), 1.0 - self.inspiration, -1.0)
        };
        let fullness = if sign > 0.0 { smooth(part) } else { 1.0 - smooth(part) };
        let flow = sign * 6.0 * part * (1.0 - part) * self.tidal_ml / (share * self.period_s());
        BreathState { phase, inspired_ml: self.tidal_ml * fullness, fullness, flow_ml_s: flow }
    }
}
