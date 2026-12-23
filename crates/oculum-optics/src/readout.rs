//! Clinical readouts of the schematic eye: refraction, blur, estimated acuity and accommodation.

use crate::eye::SchematicEye;

/// Myopia starts at −0.50 D in the relaxed eye: Flitcroft et al. 2019, "IMI – Defining and
/// Classifying Myopia", doi:10.1167/iovs.18-25957. Hyperopia uses the same distance from zero.
pub const AMETROPIA_THRESHOLD_D: f64 = 0.5;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EyeInput {
    pub axial_length_mm: f64,
    pub accommodation_d: f64,
    /// Entrance pupil: the pupil's diameter as seen from outside.
    pub pupil_mm: f64,
    pub age: f64,
}

pub const EMMETROPE: EyeInput =
    EyeInput { axial_length_mm: 24.0, accommodation_d: 0.0, pupil_mm: 4.0, age: 30.0 };

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AccommodationAmplitude {
    pub mean: f64,
    pub min: f64,
}

/// Hofstetter's expected amplitude by age (mean 18.5 − 0.3 × age, minimum 15 − 0.25 × age), as
/// quoted in doi:10.22599/bioj.303. Both are 0 once the line reaches it.
pub fn amplitude_of_accommodation(age: f64) -> AccommodationAmplitude {
    AccommodationAmplitude { mean: (18.5 - 0.3 * age).max(0.0), min: (15.0 - 0.25 * age).max(0.0) }
}

/// Near addition that leaves half of the minimum amplitude in reserve, in quarter dioptres.
pub fn reading_add(age: f64, working_distance_cm: f64) -> f64 {
    let demand = 100.0 / working_distance_cm;
    let reserve = amplitude_of_accommodation(age).min / 2.0;
    ((demand - reserve).max(0.0) * 4.0).round() / 4.0
}

#[derive(Clone, Debug, PartialEq)]
pub struct AcuityEstimate {
    /// Minimum angle of resolution, arcminutes.
    pub mar_arcmin: f64,
    pub log_mar: f64,
    /// Decimal acuity (1.0 = 20/20).
    pub decimal: f64,
    pub snellen: String,
}

/// Blur disc of 1 D of defocus through a 4 mm pupil: 3.438′ per mm of pupil and dioptre.
const REFERENCE_BLUR_ARCMIN: f64 = 4.0 * 3.4377;
const WORST_DENOMINATOR: f64 = 1200.0;

fn snellen(mar: f64) -> String {
    const LINES: [f64; 18] = [
        20., 25., 30., 40., 50., 60., 70., 80., 100., 125., 150., 200., 250., 300., 400., 600., 800., WORST_DENOMINATOR,
    ];
    let denominator = 20.0 * mar;
    if denominator > WORST_DENOMINATOR * 1.1 {
        return format!("worse than 20/{WORST_DENOMINATOR}");
    }
    let line = LINES.into_iter().min_by(|a, b| (a - denominator).abs().total_cmp(&(b - denominator).abs()));
    format!("20/{}", line.unwrap_or(WORST_DENOMINATOR))
}

/// Uncorrected distance acuity for a blur disc: MAR = 1 + D², Blendowske 2015,
/// doi:10.1097/OPX.0000000000000592, as given in Strasburger et al. 2018 (eq. 10),
/// doi:10.1177/2041669518765850: 0.8, 0.5, 0.2 and 0.1 at ½, 1, 2 and 3 D.
///
/// The fit covers natural pupils of 2–5 mm and has no pupil term. We scale D by the size of the
/// blur disc relative to a 4 mm pupil, because the disc grows with both. Best acuity is taken as
/// 20/20. The fit is not validated for blur far beyond a few dioptres.
pub fn estimate_acuity(blur_arcmin: f64) -> AcuityEstimate {
    let mar = 1.0 + (blur_arcmin / REFERENCE_BLUR_ARCMIN).powi(2);
    AcuityEstimate { mar_arcmin: mar, log_mar: mar.log10(), decimal: 1.0 / mar, snellen: snellen(mar) }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefractionClass {
    Emmetropic,
    Myopic,
    Hyperopic,
}

impl RefractionClass {
    pub fn of(relaxed_refraction_d: f64) -> Self {
        match FocusSide::of(relaxed_refraction_d) {
            FocusSide::InFront => Self::Myopic,
            FocusSide::OnRetina => Self::Emmetropic,
            FocusSide::Behind => Self::Hyperopic,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            RefractionClass::Emmetropic => "emmetropic",
            RefractionClass::Myopic => "myopic",
            RefractionClass::Hyperopic => "hyperopic",
        }
    }
}

/// Where a distant object is focused right now, accommodation included.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FocusSide {
    InFront,
    OnRetina,
    Behind,
}

impl FocusSide {
    pub fn of(refraction_d: f64) -> Self {
        if refraction_d <= -AMETROPIA_THRESHOLD_D {
            Self::InFront
        } else if refraction_d >= AMETROPIA_THRESHOLD_D {
            Self::Behind
        } else {
            Self::OnRetina
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            FocusSide::InFront => "in front of the retina",
            FocusSide::OnRetina => "on the retina",
            FocusSide::Behind => "behind the retina",
        }
    }
}

/// Everything the Optics Lab shows for one eye state. Every number comes from [`SchematicEye`].
#[derive(Clone, Debug, PartialEq)]
pub struct OpticsEvaluation {
    pub power_d: f64,
    /// Refractive error of the relaxed eye.
    pub relaxed_refraction_d: f64,
    pub relaxed_spectacle_d: f64,
    pub classification: RefractionClass,
    /// Defocus of a distant object with the present accommodation: negative = focus in front.
    pub refraction_d: f64,
    pub focus: FocusSide,
    /// Accommodation reached at the retina: relaxed minus present refraction.
    pub accommodation_d: f64,
    pub blur_disc_mm: f64,
    pub blur_arcmin: f64,
    pub acuity: AcuityEstimate,
    pub amplitude: AccommodationAmplitude,
    pub reading_add_d: f64,
}

pub fn evaluate_eye(input: &EyeInput) -> OpticsEvaluation {
    let eye = SchematicEye::at_age(input.axial_length_mm, input.accommodation_d, input.age);
    let relaxed = SchematicEye::at_age(input.axial_length_mm, 0.0, input.age);
    let refraction_d = eye.refraction_d();
    let relaxed_refraction_d = relaxed.refraction_d();
    let blur_arcmin = eye.blur_arcmin(input.pupil_mm);
    OpticsEvaluation {
        power_d: eye.paraxial().power_d,
        relaxed_refraction_d,
        relaxed_spectacle_d: relaxed.spectacle_refraction_d(),
        classification: RefractionClass::of(relaxed_refraction_d),
        refraction_d,
        focus: FocusSide::of(refraction_d),
        accommodation_d: relaxed_refraction_d - refraction_d,
        blur_disc_mm: eye.blur_disc_mm(input.pupil_mm),
        blur_arcmin,
        acuity: estimate_acuity(blur_arcmin),
        amplitude: amplitude_of_accommodation(input.age),
        reading_add_d: reading_add(input.age, 40.0),
    }
}
