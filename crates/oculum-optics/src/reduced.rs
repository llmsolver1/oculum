//! Reduced-eye clinical optics model and empirical blur/acuity mapping.
//! All powers are in dioptres (D), distances in millimetres.

pub const N_VITREOUS: f64 = 1.336;
pub const PRINCIPAL_PLANE_OFFSET_MM: f64 = 1.6;
pub const VERTEX_DISTANCE_MM: f64 = 12.0;
pub const PRINCIPAL_TO_SPECTACLE_MM: f64 = VERTEX_DISTANCE_MM + PRINCIPAL_PLANE_OFFSET_MM;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ReducedEyeInput {
    pub axial_length_mm: f64,
    pub cornea_power_d: f64,
    pub lens_power_d: f64,
    pub accommodation_d: f64,
    pub pupil_mm: f64,
    pub age: f64,
}

pub const EMMETROPE: ReducedEyeInput = ReducedEyeInput {
    axial_length_mm: 24.0,
    cornea_power_d: 43.0,
    lens_power_d: 16.64,
    accommodation_d: 0.0,
    pupil_mm: 4.0,
    age: 30.0,
};

/// Dioptric distance from principal plane to retina.
#[inline]
pub fn retinal_plane_dioptres(axial_length_mm: f64) -> f64 {
    (N_VITREOUS * 1000.0) / (axial_length_mm - PRINCIPAL_PLANE_OFFSET_MM)
}

/// Physical distance principal plane → retina, mm.
#[inline]
pub fn reduced_depth(axial_length_mm: f64) -> f64 {
    axial_length_mm - PRINCIPAL_PLANE_OFFSET_MM
}

/// Refractive error at corneal plane; negative = myopic, positive = hyperopic.
#[inline]
pub fn ocular_refraction(eye: &ReducedEyeInput) -> f64 {
    retinal_plane_dioptres(eye.axial_length_mm)
        - (eye.cornea_power_d + eye.lens_power_d + eye.accommodation_d)
}

pub fn to_spectacle_plane(ocular: f64) -> f64 {
    ocular / (1.0 + (PRINCIPAL_TO_SPECTACLE_MM / 1000.0) * ocular)
}

pub fn to_corneal_plane(spectacle: f64) -> f64 {
    spectacle / (1.0 - (PRINCIPAL_TO_SPECTACLE_MM / 1000.0) * spectacle)
}

/// Focal distance behind the principal plane for a given total power.
pub fn focal_depth_mm(total_power_d: f64) -> f64 {
    if total_power_d.abs() < 1e-6 {
        f64::INFINITY
    } else {
        (N_VITREOUS * 1000.0) / total_power_d
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AccommodationAmplitude {
    pub max: f64,
    pub mean: f64,
    pub min: f64,
}

/// Hofstetter amplitude of accommodation (dioptres) by age.
pub fn amplitude_of_accommodation(age: f64) -> AccommodationAmplitude {
    AccommodationAmplitude {
        max: (25.0 - 0.4 * age).max(0.0),
        mean: (18.5 - 0.3 * age).max(0.25),
        min: (15.0 - 0.25 * age).max(0.0),
    }
}

pub fn reading_add(age: f64, working_distance_cm: f64) -> f64 {
    let demand = 100.0 / working_distance_cm;
    let reserve = amplitude_of_accommodation(age).min / 2.0;
    let add = (demand - reserve).max(0.0);
    (add * 4.0).round() / 4.0
}

/// Diameter of the retinal blur circle, mm.
pub fn blur_circle_mm(defocus_d: f64, pupil_mm: f64, axial_length_mm: f64) -> f64 {
    let depth_m = reduced_depth(axial_length_mm) / 1000.0;
    defocus_d.abs() * pupil_mm * depth_m
}

/// Same blur circle expressed as visual angle, arcminutes.
pub fn blur_arcmin(defocus_d: f64, pupil_mm: f64, axial_length_mm: f64) -> f64 {
    let mm = blur_circle_mm(defocus_d, pupil_mm, axial_length_mm);
    (mm / reduced_depth(axial_length_mm)) * (180.0 / std::f64::consts::PI) * 60.0
}

#[derive(Clone, Debug, PartialEq)]
pub struct AcuityEstimate {
    /// Minimal angle of resolution, arcminutes.
    pub mar_arcmin: f64,
    pub log_mar: f64,
    /// Decimal acuity (1.0 = 20/20).
    pub decimal: f64,
    pub snellen: String,
    /// Approximate blur circle diameter on retina, mm.
    pub blur_circle_mm: f64,
}

const STANDARD_DENOMS: [i32; 16] = [
    15, 20, 25, 30, 40, 50, 60, 70, 80, 100, 125, 150, 200, 250, 300, 400,
];

const _EXTRA_DENOMS: [i32; 2] = [600, 800];

fn nearest_snellen(denom: f64) -> i32 {
    if denom <= 20.0 {
        return 20;
    }
    let all = [
        15, 20, 25, 30, 40, 50, 60, 70, 80, 100, 125, 150, 200, 250, 300, 400, 600, 800, 1200,
    ];
    let mut best = 1200;
    let mut best_dist = f64::INFINITY;
    for d in all {
        let dist = (f64::from(d) - denom).abs();
        if dist < best_dist {
            best = d;
            best_dist = dist;
        }
    }
    let _ = STANDARD_DENOMS;
    best
}

/// Empirical fit used only for teaching: MAR(arcmin) ≈ 1 + 56 × blurCircle(mm).
/// With a 4 mm pupil this puts ~1 D of defocus near 20/120–20/150 and ~2 D near 20/220.
pub fn estimate_acuity(eye: &ReducedEyeInput) -> AcuityEstimate {
    let defocus = ocular_refraction(eye).abs();
    let bc = blur_circle_mm(defocus, eye.pupil_mm, eye.axial_length_mm);
    let mar = (1.0 + 56.0 * bc).max(1.0);
    let denom = nearest_snellen((20.0 * mar).round());
    AcuityEstimate {
        mar_arcmin: mar,
        log_mar: mar.log10(),
        decimal: 1.0 / mar,
        snellen: format!("20/{denom}"),
        blur_circle_mm: bc,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefractionClass {
    Emmetropic,
    Myopic,
    Hyperopic,
}

impl RefractionClass {
    pub const fn label(self) -> &'static str {
        match self {
            RefractionClass::Emmetropic => "emmetropic",
            RefractionClass::Myopic => "myopic",
            RefractionClass::Hyperopic => "hyperopic",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct OpticsEvaluation {
    pub refraction_d: f64,
    pub spectacle_refraction_d: f64,
    pub focal_depth_mm: f64,
    pub blur_circle_mm: f64,
    pub blur_arcmin: f64,
    pub acuity: AcuityEstimate,
    pub amplitude: AccommodationAmplitude,
    pub reading_add_d: f64,
    pub classification: RefractionClass,
}

pub fn evaluate_reduced_eye(eye: &ReducedEyeInput) -> OpticsEvaluation {
    let refraction = ocular_refraction(eye);
    let total_power = eye.cornea_power_d + eye.lens_power_d + eye.accommodation_d;
    let classification = if refraction.abs() < 0.5 {
        RefractionClass::Emmetropic
    } else if refraction < 0.0 {
        RefractionClass::Myopic
    } else {
        RefractionClass::Hyperopic
    };
    OpticsEvaluation {
        refraction_d: refraction,
        spectacle_refraction_d: to_spectacle_plane(refraction),
        focal_depth_mm: focal_depth_mm(total_power),
        blur_circle_mm: blur_circle_mm(refraction.abs(), eye.pupil_mm, eye.axial_length_mm),
        blur_arcmin: blur_arcmin(refraction.abs(), eye.pupil_mm, eye.axial_length_mm),
        acuity: estimate_acuity(eye),
        amplitude: amplitude_of_accommodation(eye.age),
        reading_add_d: reading_add(eye.age, 40.0),
        classification,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emmetrope_is_near_zero_and_twenty_twenty() {
        let ev = evaluate_reduced_eye(&EMMETROPE);
        assert!(ev.refraction_d.abs() < 0.2);
        assert_eq!(ev.classification, RefractionClass::Emmetropic);
        assert_eq!(ev.acuity.snellen, "20/20");
        assert!(ev.focal_depth_mm.is_finite());
    }

    #[test]
    fn axial_length_drives_myopia_and_blur() {
        let base = evaluate_reduced_eye(&EMMETROPE);
        let longer = evaluate_reduced_eye(&ReducedEyeInput {
            axial_length_mm: 25.0,
            ..EMMETROPE
        });
        assert!(longer.refraction_d < base.refraction_d);
        assert!(longer.refraction_d < -1.5);
        assert_eq!(longer.classification, RefractionClass::Myopic);
        assert!(longer.blur_circle_mm > base.blur_circle_mm);
        let shorter = ReducedEyeInput {
            axial_length_mm: 23.0,
            ..EMMETROPE
        };
        assert!(ocular_refraction(&shorter) > 0.5);
    }

    #[test]
    fn blur_scales_with_pupil_and_defocus_and_amplitude_declines() {
        let b1 = blur_circle_mm(1.0, 3.0, 24.0);
        let b2 = blur_circle_mm(1.0, 6.0, 24.0);
        let b3 = blur_circle_mm(2.0, 3.0, 24.0);
        assert!((b2 - 2.0 * b1).abs() < 1e-9);
        assert!((b3 - 2.0 * b1).abs() < 1e-9);
        assert!(amplitude_of_accommodation(30.0).mean > amplitude_of_accommodation(60.0).mean);
        let blurred = estimate_acuity(&ReducedEyeInput {
            axial_length_mm: 25.0,
            ..EMMETROPE
        });
        assert!(blurred.mar_arcmin > 1.0);
        assert!(blurred.log_mar > 0.0);
    }
}
