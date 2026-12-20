//! Clinical optics for OCULUM: a reduced-eye refraction/acuity model and an exact 2D meridional
//! ray tracer through four spherical refracting surfaces.

#![forbid(unsafe_code)]

pub mod raytrace;
pub mod reduced;

pub use raytrace::{
    CAUSTIC_HEIGHTS, RayError, RayPath, RaySurface, RayTraceResult, SurfaceGeometry, SurfaceName,
    TraceOptions, Vec2, build_surfaces, trace_fan, trace_ray,
};
pub use reduced::{
    AcuityEstimate, EMMETROPE, N_VITREOUS, OpticsEvaluation, PRINCIPAL_PLANE_OFFSET_MM,
    PRINCIPAL_TO_SPECTACLE_MM, ReducedEyeInput, VERTEX_DISTANCE_MM, amplitude_of_accommodation,
    blur_arcmin, blur_circle_mm, estimate_acuity, evaluate_reduced_eye, focal_depth_mm,
    ocular_refraction, reading_add, reduced_depth, retinal_plane_dioptres, to_corneal_plane,
    to_spectacle_plane,
};
