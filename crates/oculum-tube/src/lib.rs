//! Vessels, nerves, bronchi and ducts as centre lines with a radius. Only these are stored; the
//! tube is made for the size it has on the screen, so it is round at every zoom.
//! Lengths in metres.
pub mod codec;
mod curve;
mod fit;
mod joint;
mod store;
mod tube;
mod vector;

pub use curve::Line;
pub use fit::{Limits, fit};
pub use joint::{End, Tree};
pub use store::{Drawn, Picture, Store, level};
pub use tube::{Mesh, View, Wall, make};
pub use vector::V3;

/// A point that the curve goes through.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Knot {
    pub at: V3,
    pub radius: f32,
}

#[cfg(test)]
mod tests;
