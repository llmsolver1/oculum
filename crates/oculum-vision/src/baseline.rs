//! Illustrative seeded lesion table for the baseline "10-year accumulation" scenario.
//!
//! Positions are visual-field degrees (x = viewer's right, y up), not measured perimetry. Labels
//! name the FIELD side: for OD the temporal field is +x (blind spot at +15°); for OS the temporal
//! field is −x (blind spot at −15°), so OS "nasal" lesions sit at positive x. Sizes are
//! chosen so the right eye's central-30° model loss in 2026 echoes the patient's subjective
//! estimate of about 7%; the left eye is milder. A lesion takes `APPEAR_YEARS` to reach its depth,
//! and the last ones start early enough to finish on this timeline. Every lesion avoids the foveola
//! (fixation). All lesions except `od-2025` avoid the physiological blind spot; `od-2025` models
//! the reported mid-2025 "new larger blind spot" as an enlargement centred on the right eye's
//! physiological blind spot (rx 4.5°, ry 5.5° versus the normal 2.7° × 3.7°). Its cause is open:
//! papilloedema during meningitis, MEWDS, AZOOR or myopic peripapillary atrophy are all candidates
//! (discriminated by OCT RNFL/ONH, peripapillary FAF/ICGA and a measured blind spot on 24-2).

use crate::types::*;

macro_rules! scotoma {
    ($id:literal, $label:literal, $x:literal, $y:literal, $rx:literal, $ry:literal, $rot:literal, $depth:literal, $feather:literal, $appear:literal, $kind:ident) => {
        Scotoma {
            id: $id,
            center: Vec2::new($x, $y),
            rx: $rx,
            ry: $ry,
            rotation_deg: $rot,
            depth: $depth,
            feather: $feather,
            kind: Some(LesionKind::$kind),
            label: Some($label),
            appear_year: Some($appear),
            grow_year: None,
            grow_to: None,
            shimmer: None,
            shimmer_width_deg: None,
        }
    };
    ($id:literal, $label:literal, $x:literal, $y:literal, $rx:literal, $ry:literal, $rot:literal, $depth:literal, $feather:literal, $appear:literal, $kind:ident, $shimmer:literal) => {
        Scotoma {
            id: $id,
            center: Vec2::new($x, $y),
            rx: $rx,
            ry: $ry,
            rotation_deg: $rot,
            depth: $depth,
            feather: $feather,
            kind: Some(LesionKind::$kind),
            label: Some($label),
            appear_year: Some($appear),
            grow_year: None,
            grow_to: None,
            shimmer: Some($shimmer),
            shimmer_width_deg: None,
        }
    };
}

pub static BASELINE_OD: [Scotoma; 12] = [
    scotoma!("od-1", "2014 · paracentral", 6.5, 4.0, 2.16, 1.84, 20.0, 0.92, 0.7, 2014.3, Dead),
    scotoma!("od-2", "2015 · inferonasal", -9.0, -6.0, 1.84, 2.21, -15.0, 0.9, 0.7, 2015.1, Dead),
    scotoma!("od-3", "2016 · near fixation", 3.3, -2.7, 1.33, 1.15, 10.0, 0.95, 0.55, 2016.4, Dead),
    scotoma!("od-4", "2017 · superotemporal", 17.0, 8.0, 2.39, 2.02, 8.0, 0.9, 0.75, 2017.2, Dead),
    scotoma!("od-5", "2018 · superonasal", -14.0, 11.0, 2.02, 2.3, -25.0, 0.9, 0.75, 2018.6, Dead),
    scotoma!("od-6", "2019 · superior", -5.0, 15.0, 1.93, 1.66, 12.0, 0.88, 0.7, 2019.5, Dead),
    scotoma!("od-7", "2020 · inferotemporal", 11.0, -10.0, 2.3, 1.75, 30.0, 0.9, 0.75, 2020.8, Dead),
    scotoma!("od-8", "2021 · nasal", -18.0, -3.0, 1.66, 1.93, 5.0, 0.88, 0.7, 2021.7, Dead),
    scotoma!("od-9", "2022 · superior paracentral", 2.0, 9.5, 1.56, 1.84, -10.0, 0.9, 0.65, 2022.9, Dead),
    scotoma!("od-10", "2023 · inferior", -7.0, -16.0, 2.3, 1.93, 18.0, 0.88, 0.75, 2023.6, Dead),
    // Enlargement of the physiological blind spot itself (centred on the disc projection at
    // +15°, −1.5°; see `field::blind_spot_for`), not a separate paracentral lesion.
    scotoma!("od-2025", "mid-2025 · enlarged blind spot", 15.0, -1.5, 4.5, 5.5, 0.0, 0.95, 0.9, 2025.45, Ischemic, 0.12),
    scotoma!("od-2026", "2026 · new / enlarged area", 8.8, -6.8, 3.22, 2.76, 35.0, 0.94, 0.85, 2025.9, Ischemic, 0.1),
];

pub static BASELINE_OS: [Scotoma; 7] = [
    scotoma!("os-1", "2015 · superior", -5.0, 6.0, 1.75, 1.5, 15.0, 0.88, 0.65, 2015.8, Dead),
    scotoma!("os-2", "2017 · inferonasal", 8.0, -7.0, 1.6, 1.85, -20.0, 0.88, 0.65, 2017.9, Dead),
    scotoma!("os-3", "2019 · inferotemporal", -12.0, -9.0, 1.85, 1.5, 20.0, 0.86, 0.7, 2019.1, Dead),
    scotoma!("os-4", "2020 · superonasal", 12.0, 9.0, 1.5, 1.75, 10.0, 0.88, 0.65, 2020.5, Dead),
    scotoma!("os-5", "2022 · paracentral", -2.0, -3.6, 1.05, 0.95, 0.0, 0.92, 0.5, 2022.2, Dead),
    scotoma!("os-6", "2025 · superior", 5.0, 14.0, 2.4, 2.0, -12.0, 0.9, 0.75, 2025.6, Ischemic, 0.08),
    scotoma!("os-7", "2026 · temporal", -22.0, 7.0, 2.1, 1.8, 25.0, 0.88, 0.7, 2025.9, Dead),
];

pub const BASELINE_YEAR_MIN: f64 = 2014.0;
pub const BASELINE_YEAR_MAX: f64 = 2026.0;

pub fn baseline_lesions(eye: MonocularEye) -> &'static [Scotoma] {
    match eye {
        MonocularEye::OD => &BASELINE_OD,
        MonocularEye::OS => &BASELINE_OS,
    }
}

/// Baseline 10-year accumulation model at a given (fractional) year.
pub fn make_baseline_model(eye: MonocularEye, year: f64) -> FieldModel {
    let mut model = FieldModel::empty(
        match eye {
            MonocularEye::OD => "baseline-OD",
            MonocularEye::OS => "baseline-OS",
        },
        eye,
        year,
    );
    model.scotomas = baseline_lesions(eye).to_vec();
    model
}
