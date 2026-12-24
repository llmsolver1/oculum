//! Rigged mesh scenes. See `README.md`.
mod codec;
pub mod held;
pub mod format;
#[cfg(feature = "gpu")]
pub mod gpu;
pub mod math;
pub mod presets;
pub mod script;
pub mod spray;

pub use format::{Joint, Material, Part, Scene, Surface, Vertex};
pub use math::{Affine, Quat, Rigid, Stretch, V3};
pub use script::{Camera, Frame, Script, Step};
