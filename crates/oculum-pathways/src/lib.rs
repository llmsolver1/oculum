//! Cause maps: press a part of the heart or of the way of seeing, and calculate what follows.
//!
//! A network of parts and links, a state (what is blocked, since when, in which variant), and an effect
//! that is always found by walking the network. Heart: blood left in each segment, order of activation,
//! twelve leads. Eye: field of each eye, layers of the retina without blood, reaction of the pupils.
//! Every rule that took part comes with a short reason and its sources.
//!
//! A teaching model. It names no diagnosis and gives no advice; its limits are in the README.

#![forbid(unsafe_code)]

pub mod eye;
pub mod heart;
pub mod layout;
pub mod network;
pub mod state;
pub mod why;

pub use network::{Carries, Kind, Layer, Link, Mesh, Network, Part, Way};
pub use state::{Dominance, Fault, Organ, Stage, State, Variants};

/// The calculated result for either organ.
pub enum Effect {
    Heart(Box<heart::Effect>),
    Eye(Box<eye::Effect>),
}

pub fn effect(state: &State) -> Effect {
    match state.organ {
        Organ::Heart => Effect::Heart(Box::new(heart::effect(state))),
        Organ::Eye => Effect::Eye(Box::new(eye::effect(state))),
    }
}
