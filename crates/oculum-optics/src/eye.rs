//! The one schematic eye behind the ray trace and every dioptre readout.
//!
//! Navarro's four-surface eye: Navarro, Santamaría & Bescós, "Accommodation-dependent model of the
//! human eye with aspherics", J Opt Soc Am A 1985;2:1273, doi:10.1364/JOSAA.2.001273.
//! - Relaxed radii, conics, thicknesses and 589 nm indices as tabulated for the same eye by
//!   Escudero-Sanz & Navarro 1999, doi:10.1364/JOSAA.16.001881.
//! - Accommodation terms as given by US patent 6979084 (fig. 8) and, as rates of change, by Atchison
//!   & Charman 2024, doi:10.1111/opo.13406 (PMC11629846). The two differ in the sign of the
//!   anterior conic term; the peer-reviewed value is used. It has no effect on focus.
//!
//! Two changes to the published eye, both 0 in the relaxed eye of 30 years:
//! - Navarro's lens thickens by only 0.03 mm for each dioptre. 13 in-vivo studies found 0.04 to 0.08
//!   (table 4 of doi:10.1364/BOE.9.001272), and with a constant volume the published lens would even
//!   grow wider. A term linear in A is added to the thickness and to the depth of the chamber.
//! - Age: radii, thickness, chamber depth and index change by the yearly rates of Dubbelman et al., as
//!   tabulated in doi:10.1016/j.optom.2018.02.002 (PMC6318498). Only the change since 30 is used.
//!
//! Simplified: one wavelength, surfaces centred on one axis, a uniform lens index, a flat retina,
//! and ametropia that is purely axial (only the vitreous length changes).

use crate::raytrace::{RaySurface, SurfaceName};

pub const N_CORNEA: f64 = 1.376;
pub const N_AQUEOUS: f64 = 1.3374;
pub const N_LENS: f64 = 1.42;
pub const N_VITREOUS: f64 = 1.336;
/// Spectacle lens to corneal apex.
pub const VERTEX_DISTANCE_MM: f64 = 12.0;
/// Largest lens parameter used, enough for the 9.5 D mean amplitude of a 30-year-old.
const MAX_LENS_PARAMETER: f64 = 12.0;
/// Measured thickening and forward shift beyond Navarro's terms, mm for each unit of A.
const EXTRA_THICKNESS: f64 = 0.036;
const EXTRA_SHIFT: f64 = 0.020;
/// Age of the eye as tabulated here, and of the app's eye.
pub const REFERENCE_AGE: f64 = 30.0;
/// Eye whose relaxed focus falls on the retina; accommodation is calibrated in it.
const EMMETROPIC_LENGTH_MM: f64 = 24.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SchematicEye {
    /// Corneal apex to retina.
    pub axial_length_mm: f64,
    /// Navarro's lens parameter A. The dioptres that reach the retina are slightly fewer.
    lens_parameter: f64,
    age: f64,
}

/// Paraxial (first-order) optics of the four surfaces, from the corneal apex.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Paraxial {
    pub power_d: f64,
    pub cornea_power_d: f64,
    pub lens_power_d: f64,
    /// First principal plane, behind the corneal apex.
    pub first_principal_mm: f64,
    /// Second principal plane, behind the corneal apex.
    pub second_principal_mm: f64,
    /// Image of a distant object, behind the corneal apex.
    pub focus_mm: f64,
}

impl SchematicEye {
    /// The eye with its lens accommodated by `accommodation_d` dioptres, measured by what the change
    /// does at the retina of an emmetropic eye.
    pub fn new(axial_length_mm: f64, accommodation_d: f64) -> Self {
        Self::at_age(axial_length_mm, accommodation_d, REFERENCE_AGE)
    }

    /// The same for a lens of another age, from 18 to 70 years.
    pub fn at_age(axial_length_mm: f64, accommodation_d: f64, age: f64) -> Self {
        let age = age.clamp(18.0, 70.0);
        let reached = |lens_parameter| {
            let at = |lens_parameter| Self { axial_length_mm: EMMETROPIC_LENGTH_MM, lens_parameter, age }.refraction_d();
            at(0.0) - at(lens_parameter)
        };
        let (mut low, mut high) = (0.0, MAX_LENS_PARAMETER);
        if accommodation_d > 0.0 {
            for _ in 0..48 {
                let mid = 0.5 * (low + high);
                if reached(mid) < accommodation_d { low = mid } else { high = mid }
            }
        }
        Self { axial_length_mm, lens_parameter: low, age }
    }

    pub fn surfaces(&self) -> [RaySurface; 4] {
        let a = self.lens_parameter;
        let l = (a + 1.0).ln();
        let years = self.age - REFERENCE_AGE;
        let lens_z = 0.55 + 3.05 - 0.05 * l - EXTRA_SHIFT * a - 0.010 * years;
        let thickness = 4.0 + 0.1 * l + EXTRA_THICKNESS * a + 0.0236 * years;
        let n_lens = N_LENS + 9.0e-5 * (10.0 * a + a * a) - 0.00039 * years;
        let surface = |name, z, radius, conic, n_before, n_after, aperture| RaySurface {
            name, z, radius, conic, n_before, n_after, aperture,
        };
        [
            surface(SurfaceName::CorneaAnterior, 0.0, 7.72, -0.26, 1.0, N_CORNEA, 5.75),
            surface(SurfaceName::CorneaPosterior, 0.55, 6.5, 0.0, N_CORNEA, N_AQUEOUS, 5.75),
            surface(SurfaceName::LensAnterior, lens_z, 10.2 - 1.75 * l - 0.057 * years, -3.1316 - 0.34 * l, N_AQUEOUS, n_lens, 4.75),
            surface(
                SurfaceName::LensPosterior,
                lens_z + thickness,
                -6.0 + 0.2294 * l + 0.012 * years,
                -1.0 - 0.125 * l,
                n_lens,
                N_VITREOUS,
                4.75,
            ),
        ]
    }

    pub fn paraxial(&self) -> Paraxial {
        let s = self.surfaces();
        let [a, _, c, d] = system(&s);
        let last = s[3].z;
        let focal = -N_VITREOUS / c;
        Paraxial {
            power_d: -1000.0 * c,
            cornea_power_d: -1000.0 * system(&s[..2])[2],
            lens_power_d: -1000.0 * system(&s[2..])[2],
            first_principal_mm: (d - 1.0) / c,
            second_principal_mm: last + focal * (a - 1.0),
            focus_mm: last + focal * a,
        }
    }

    /// Object vergence at the first principal plane that this eye focuses on its retina: 0 for a
    /// distant object, negative for a near one. In the relaxed eye this is the refractive error.
    pub fn refraction_d(&self) -> f64 {
        let p = self.paraxial();
        1000.0 * N_VITREOUS / (self.axial_length_mm - p.second_principal_mm) - p.power_d
    }

    /// The same vergence measured in the spectacle plane.
    pub fn spectacle_refraction_d(&self) -> f64 {
        let k = self.refraction_d();
        let distance_m = (VERTEX_DISTANCE_MM + self.paraxial().first_principal_mm) / 1000.0;
        k / (1.0 + distance_m * k)
    }

    /// Diameter of the retinal blur disc of a distant point, by similar triangles behind the second
    /// principal plane.
    pub fn blur_disc_mm(&self, pupil_mm: f64) -> f64 {
        let p = self.paraxial();
        let to_focus = p.focus_mm - p.second_principal_mm;
        pupil_mm * (self.axial_length_mm - p.focus_mm).abs() / to_focus
    }

    /// The same disc as a visual angle.
    pub fn blur_arcmin(&self, pupil_mm: f64) -> f64 {
        // The nodal distance is the principal distance over the vitreous index.
        let nodal_mm = (self.axial_length_mm - self.paraxial().second_principal_mm) / N_VITREOUS;
        (self.blur_disc_mm(pupil_mm) / nodal_mm).to_degrees() * 60.0
    }
}

/// Ray-transfer matrix [a, b, c, d] of consecutive surfaces, acting on (height, index × slope).
fn system(surfaces: &[RaySurface]) -> [f64; 4] {
    let mut m = [1.0, 0.0, 0.0, 1.0];
    let mut z = surfaces[0].z;
    for s in surfaces {
        let gap = (s.z - z) / s.n_before;
        m = [m[0] + gap * m[2], m[1] + gap * m[3], m[2], m[3]];
        let power = (s.n_after - s.n_before) / s.radius;
        m = [m[0], m[1], m[2] - power * m[0], m[3] - power * m[1]];
        z = s.z;
    }
    m
}
