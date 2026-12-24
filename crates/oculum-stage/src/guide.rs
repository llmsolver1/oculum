//! The camera of a mesh guide at any moment: the script's own, which can move, with the reader's
//! turn, zoom and shift on top.
use crate::reproject::{Eye, Lens};
use oculum_scene::{Camera, Scene, Script, V3};
use serde::{Deserialize, Serialize};

/// Distance in mm that the depths of a picture count from.
pub const NEAR: f32 = 2.;

/// The moment a guide shows, and the reader's camera.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Pose {
    pub step: u32,
    /// Seconds into the step.
    pub t: f32,
    /// The step before, the time it was left at, and how far the change has come, 0 to 1.
    pub from: Option<(u32, f32, f32)>,
    /// Added yaw and pitch (radians) and log distance.
    pub orbit: [f32; 3],
    /// Shift of the picture, right and down, in picture heights.
    pub pan: [f32; 2],
    /// Height of the picture divided by the height the script's camera was framed for.
    pub fit: f32,
    /// Label to mark: its index in the step plus one, or 0.
    pub highlight: u32,
}
impl Pose {
    pub fn from(&self) -> Option<(usize, f32, f32)> {
        self.from.map(|(step, t, progress)| (step as usize, t, progress))
    }
    /// The same view `later` seconds on, if a change of step takes `whole` seconds. A picture that takes
    /// long is drawn for the moment when it will be ready.
    pub fn ahead(self, later: f32, whole: f32) -> Self {
        let from = self.from.map(|(step, t, progress)| (step, t, progress + later.max(0.) / whole.max(1e-3))).filter(|f| f.2 < 1.);
        Self { from, ..self }
    }
    /// The script's camera with the reader's changes.
    pub fn camera(&self, script: Camera) -> Camera {
        let half = (script.fov.to_radians() * 0.5).tan() * self.fit.clamp(0.2, 12.);
        let [yaw, pitch, zoom] = self.orbit;
        Camera { fov: 2. * half.atan().to_degrees(), ..script }.orbit(yaw, pitch, zoom, self.pan)
    }
}

/// The steps to prepare while one is shown, the likeliest first: the next, the one after it, the one
/// before, then the nearest. `few`: only the two beside it.
pub fn order(step: usize, count: usize, few: bool) -> Vec<usize> {
    let mut steps: Vec<usize> = (0..count).filter(|&i| i != step && (!few || i.abs_diff(step) == 1)).collect();
    let rank = |i: usize| match i as i64 - step as i64 {
        1 => 0,
        2 => 1,
        -1 => 2,
        d => 2 * d.unsigned_abs() + u64::from(d < 0),
    };
    steps.sort_by_key(|&i| rank(i));
    steps
}

/// The same camera for moving pictures.
pub fn eye(camera: &Camera, aspect: f32) -> Eye {
    let back = (camera.eye - camera.target).unit_or(V3::Z);
    let right = camera.up.cross(back).unit_or(V3::X);
    let half = (camera.fov.to_radians() * 0.5).tan();
    Lens {
        eye: camera.eye.arr(),
        right: right.arr(),
        up: back.cross(right).arr(),
        forward: (-back).arr(),
        scale: [1. / (half * aspect), 1. / half],
        shift: [0.; 2],
        near: NEAR,
        distance: (camera.eye - camera.target).len(),
    }
    .eye()
}
/// Where the guide is seen from at `t` seconds into the step of `pose`.
pub fn camera(script: &Script, pose: &Pose, t: f64, aspect: f32) -> Eye {
    // Without parts and joints only the camera is left to work out.
    thread_local! { static NOTHING: Scene = Scene::new(""); }
    let frame = NOTHING.with(|scene| script.frame(scene, pose.step as usize, t as f32, pose.from()));
    eye(&pose.camera(frame.camera), aspect)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_of_step_is_drawn_for_later() {
        let pose = Pose { step: 2, from: Some((1, 4., 0.25)), ..Default::default() };
        assert_eq!(pose.ahead(0.45, 0.9).from, Some((1, 4., 0.75)));
        assert_eq!(pose.ahead(1.2, 0.9).from, None, "it will be over by then");
        assert_eq!(pose.ahead(-1., 0.9), pose);
    }
}
