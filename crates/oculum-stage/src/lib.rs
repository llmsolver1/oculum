//! The rules of the 3D stage, without a browser, a GPU or a user interface: every function takes
//! the time as an argument. The render worker of the app applies them to real pictures.
//!
//! `cargo test -p oculum-stage` also runs `tests/stage.rs`: the whole stage on simulated devices,
//! with scripted input and a check of every display frame.
#![forbid(unsafe_code)]

pub mod cost;
pub mod detail;
pub mod enlarge;
pub mod film;
pub mod flight;
pub mod guide;
pub mod jobs;
pub mod phases;
pub mod level;
pub mod plan;
pub mod report;
pub mod reproject;
pub mod source;
pub mod store;
pub mod tiles;
pub mod waiting;
