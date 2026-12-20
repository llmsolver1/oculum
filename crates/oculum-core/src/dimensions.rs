//! Anatomical dimensions of the model eye in millimetres.
//!
//! World space uses the optical axis as +Z (cornea anterior), +Y superior and +X temporal for the
//! right eye. Geometry in the shader is authored around the globe centre at the origin with the
//! cornea towards +Z.

/// Schematic population-average dimensions of the right eye.
#[derive(Clone, Copy, Debug)]
pub struct Dimensions {
    // fibrous coat
    pub sclera_outer_r: f32,
    pub sclera_r: f32,
    pub conjunctiva_r: f32,
    pub cornea_r: f32,
    pub cornea_q: f32,
    pub cornea_semi_diameter: f32,
    pub cornea_thickness: f32,
    pub cornea_posterior_r: f32,
    // vascular coat
    pub choroid_r: f32,
    pub rpe_r: f32,
    pub ciliary_outer_r: f32,
    pub ciliary_inner_r: f32,
    // neural coat
    pub retina_r: f32,
    pub macula_r: f32,
    pub fovea_r: f32,
    pub disc_r: f32,
    pub disc_angle_deg: f32,
    pub disc_superior_offset: f32,
    pub nerve_r: f32,
    pub nerve_length: f32,
    // lens
    pub lens_anterior_r: f32,
    pub lens_posterior_r: f32,
    pub lens_semi_diameter: f32,
    pub lens_anterior_offset: f32,
    pub lens_thickness_approx: f32,
    // anterior chamber / aperture
    pub anterior_chamber_depth: f32,
    pub pupil_r: f32,
    pub pupil_min_r: f32,
    pub pupil_max_r: f32,
    // vitreous
    pub vitreous_r: f32,
    // orbit
    pub muscle_r: f32,
    pub muscle_globe_r: f32,
    pub orbit_apex_y: f32,
    pub orbit_apex_z: f32,
    // optics
    pub n_cornea: f32,
    pub n_aqueous: f32,
    pub n_lens: f32,
    pub n_vitreous: f32,
    pub cornea_power_d: f32,
    pub lens_power_d: f32,
    pub principal_plane_offset: f32,
    pub emmetrope_axial_length: f32,
    pub posterior_nodal_distance_mm: f32,
}

pub const D: Dimensions = Dimensions {
    sclera_outer_r: 12.0,
    sclera_r: 11.8,
    conjunctiva_r: 12.12,
    cornea_r: 7.8,
    cornea_q: -0.26,
    cornea_semi_diameter: 5.75,
    cornea_thickness: 0.53,
    cornea_posterior_r: 6.5,
    choroid_r: 11.35,
    rpe_r: 11.18,
    ciliary_outer_r: 5.9,
    ciliary_inner_r: 5.0,
    retina_r: 11.05,
    macula_r: 2.75,
    fovea_r: 0.9,
    disc_r: 0.85,
    disc_angle_deg: 15.0,
    disc_superior_offset: 0.35,
    nerve_r: 1.6,
    nerve_length: 11.0,
    lens_anterior_r: 10.0,
    lens_posterior_r: 6.0,
    lens_semi_diameter: 4.75,
    lens_anterior_offset: 3.6,
    lens_thickness_approx: 3.8,
    anterior_chamber_depth: 3.0,
    pupil_r: 2.0,
    pupil_min_r: 1.0,
    pupil_max_r: 4.0,
    vitreous_r: 10.85,
    muscle_r: 1.15,
    muscle_globe_r: 12.45,
    orbit_apex_y: -24.0,
    orbit_apex_z: -26.0,
    n_cornea: 1.376,
    n_aqueous: 1.336,
    n_lens: 1.42,
    n_vitreous: 1.336,
    cornea_power_d: 43.0,
    lens_power_d: 16.64,
    principal_plane_offset: 1.6,
    emmetrope_axial_length: 24.0,
    posterior_nodal_distance_mm: 17.0,
};

#[inline]
pub fn deg2rad(deg: f64) -> f64 {
    deg * std::f64::consts::PI / 180.0
}

#[inline]
pub fn rad2deg(rad: f64) -> f64 {
    rad * 180.0 / std::f64::consts::PI
}

/// Half-angle the corneal cap subtends at its own centre of curvature.
pub fn cornea_half_angle() -> f64 {
    (f64::from(D.cornea_semi_diameter) / f64::from(D.cornea_r)).asin()
}

/// How far the corneal apex stands proud of the limbus plane.
pub fn cornea_sagitta() -> f64 {
    f64::from(D.cornea_r) * (1.0 - cornea_half_angle().cos())
}

/// Polar angle from the anterior pole at which the sclera reaches the limbus.
pub fn limbus_theta() -> f64 {
    (f64::from(D.cornea_semi_diameter) / f64::from(D.sclera_r)).asin()
}

pub fn limbus_y() -> f64 {
    f64::from(D.sclera_r) * limbus_theta().cos()
}

/// Anterior corneal pole (local +Y frame).
pub fn cornea_apex_y() -> f64 {
    limbus_y() + cornea_sagitta()
}

/// Centre of curvature of the corneal cap (local +Y frame).
pub fn cornea_centre_y() -> f64 {
    cornea_apex_y() - f64::from(D.cornea_r)
}

/// Corneal apex to retina — the axial length a biometer measures.
pub fn axial_length() -> f64 {
    cornea_apex_y() + f64::from(D.retina_r)
}

pub fn lens_anterior_y() -> f64 {
    cornea_apex_y() - f64::from(D.lens_anterior_offset)
}

pub fn lens_anterior_centre() -> f64 {
    lens_anterior_y() - f64::from(D.lens_anterior_r)
}

pub fn lens_equator_y() -> f64 {
    let r = f64::from(D.lens_anterior_r);
    let sd = f64::from(D.lens_semi_diameter);
    lens_anterior_centre() + (r * r - sd * sd).sqrt()
}

pub fn lens_posterior_y() -> f64 {
    let r = f64::from(D.lens_posterior_r);
    let sd = f64::from(D.lens_semi_diameter);
    lens_equator_y() - (r - (r * r - sd * sd).sqrt())
}

pub fn lens_posterior_centre() -> f64 {
    lens_posterior_y() + f64::from(D.lens_posterior_r)
}

pub fn lens_thickness() -> f64 {
    lens_anterior_y() - lens_posterior_y()
}

/// Anterior corneal surface sag at radius `r` (aspheric prolate, Q ≈ −0.26).
pub fn cornea_sag(r: f64) -> f64 {
    let c = 1.0 / f64::from(D.cornea_r);
    let q = f64::from(D.cornea_q);
    let inside = (1.0 - (1.0 + q) * c * c * r * r).max(0.0);
    (c * r * r) / (1.0 + inside.sqrt())
}

/// Optic disc centre in fundus coordinates (mm; temporal positive, superior positive).
pub fn disc_fundus_u() -> f64 {
    -f64::from(D.retina_r) * deg2rad(f64::from(D.disc_angle_deg))
}

pub fn disc_fundus_v() -> f64 {
    f64::from(D.disc_superior_offset)
}

pub const CORNEA_HALF_ANGLE_DEG: f64 = 47.5;
pub const LIMBUS_THETA_DEG: f64 = 29.2;

// Scalar constants mirroring the derived values above (kept in sync by the unit test).
pub const AXIAL_LENGTH: f64 = 23.883_810_282_789_774;
pub const CORNEA_APEX_Y: f64 = 12.833_810_282_789_775;
pub const LIMBUS_Y: f64 = 10.304_246_697_357_359;
pub const CORNEA_HALF_ANGLE: f64 = 0.828_886_570_367_385;
pub const CORNEA_SAGITTA: f64 = 2.529_563_585_432_417;
pub const LIMBUS_THETA: f64 = 0.508_981_536_692_138_9;
pub const LENS_THICKNESS: f64 = 3.534_422_471_947_183_7;
