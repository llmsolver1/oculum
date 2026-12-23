//! Clinical optics for OCULUM: one schematic eye ([`SchematicEye`]), its exact meridional ray trace,
//! the clinical readouts derived from it, and the shape of the front of the eye ([`FrontEye`]).

#![forbid(unsafe_code)]

pub mod eye;
pub mod front;
pub mod raytrace;
pub mod readout;

pub use eye::{N_VITREOUS, Paraxial, REFERENCE_AGE, SchematicEye, VERTEX_DISTANCE_MM};
pub use front::FrontEye;
pub use raytrace::{
    RayError, RayPath, RaySurface, RayTraceResult, SurfaceGeometry, SurfaceName, TraceOptions, Vec2, trace_fan,
    trace_ray,
};
pub use readout::{
    AcuityEstimate, AccommodationAmplitude, EMMETROPE, EyeInput, FocusSide, OpticsEvaluation, RefractionClass,
    amplitude_of_accommodation, estimate_acuity, evaluate_eye, reading_add,
};
