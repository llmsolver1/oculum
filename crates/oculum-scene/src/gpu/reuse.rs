//! What a tile of the picture depends on, and a lamp that stays where it is. No GPU calls.
//!
//! Which tiles still hold is not decided here: `oculum_stage::store` keeps the books.
use super::ids::basis;
use super::plan::{FAINT, FIRM, HIDDEN, Rect, cover, has_body, tiles_of};
use super::pose::Bounds;
use super::upload::SceneGpu;
use super::View;
use crate::format::Scene;
use crate::math::{V3, v3};
use crate::script::{Camera, Frame, Script};
use std::hash::{DefaultHasher, Hash, Hasher};

/// The key light, fixed in the scene for a whole step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lamp {
    /// Direction to the lamp.
    pub toward: V3,
    /// Everything that can throw a shadow during the step.
    pub min: V3,
    pub max: V3,
    /// The place that the shadow map covers.
    pub centre: V3,
    pub radius: f32,
}
impl Lamp {
    /// Where the lamp hangs for somebody who looks through `camera`: over the left shoulder.
    pub fn over(camera: &Camera) -> V3 {
        let [right, up, back] = basis(camera);
        (right * -0.60 + up * 0.70 + back * 0.68).unit()
    }
    /// The lamp of a step: from its first camera, for all that moves in it.
    pub fn of_step(gpu: &SceneGpu, scene: &Scene, script: &Script, step: usize, aspect: f32) -> Lamp {
        let s = &script.steps[step];
        let camera = s.camera_at(0.);
        let mut all = Bounds::NONE;
        // Four moments a second: what moves faster than that between them stays near.
        for i in 0..=(s.seconds * 4.).ceil() as u32 {
            let frame = script.frame(scene, step, i as f32 / 4., None);
            for (part, opacity) in gpu.parts.iter().zip(&frame.opacity) {
                if *opacity >= FAINT && has_body(part.kind) && part.indices > 0 {
                    all = all.union(part.reach.bounds(&frame.joints));
                }
            }
        }
        if all.is_empty() {
            all = Bounds { min: camera.target, max: camera.target };
        }
        let radius = (camera.fov.to_radians() * 0.5).tan() * (camera.eye - camera.target).len() * (1. + aspect * aspect).sqrt() * 1.15;
        let edge = v3(5., 5., 5.);
        Lamp { toward: Lamp::over(&camera), min: all.min - edge, max: all.max + edge, centre: camera.target, radius }
    }
}

/// Movement in mm below which a pose counts as the same.
pub const STILL: f32 = 0.005;
/// Reach of a shadow's soft edge in mm: the widest search in `lit.wgsl`, and the filter.
const EDGE: f32 = 14.;

/// One number for each tile of `side` pixels: whatever can change its pixels while camera, lamp and
/// quality stay. Equal numbers, equal pixels. Row by row from the top left.
pub fn facts(gpu: &SceneGpu, frame: &Frame, view: &View, size: [u32; 2], side: u32) -> Vec<u64> {
    let grid = size.map(|v| v.div_ceil(side));
    let mut tiles = vec![0u64; (grid[0] * grid[1]) as usize];
    let camera = &view.camera;
    let axes = basis(camera);
    let tan_y = (camera.fov.to_radians() * 0.5).tan().max(1e-3);
    let aspect = size[0] as f32 / size[1] as f32;
    let distance = (camera.eye - camera.target).len().max(1.);
    let near = (distance * 0.01).clamp(0.2, 5.);
    let seen = |b: Bounds| cover(b, camera.eye, axes, [tan_y * aspect, tan_y], near, size);
    // As in `job.rs` and `post.wgsl`: how far occlusion looks around, in pixels at a distance.
    let radius = (tan_y * distance * 0.16).clamp(1.5, 30.);
    let reach = |b: Bounds| {
        let depth = b.corners().into_iter().map(|c| (camera.eye - c).dot(axes[2])).fold(f32::MAX, f32::min).max(near);
        (radius * size[1] as f32 * 0.5 / (tan_y * depth)).min(220.) + 12.
    };
    let lamp = view.lamp;
    for (i, part) in gpu.parts.iter().enumerate() {
        let opacity = frame.opacity.get(i).copied().unwrap_or(0.);
        if opacity < HIDDEN || part.indices == 0 {
            continue;
        }
        let mut hash = DefaultHasher::new();
        let mut number = |v: f32, step: f32| ((v / step).round() as i64).hash(&mut hash);
        for (j, min, max) in &part.reach.joints {
            // Where the joint takes the corners of what it moves.
            for c in (Bounds { min: *min, max: *max }).corners() {
                frame.joints[*j as usize].apply(c).arr().into_iter().for_each(|v| number(v, STILL));
            }
        }
        number(opacity, 1e-3);
        number(frame.glass.get(i).copied().unwrap_or(0.), 1e-3);
        number(frame.flow.get(i).copied().unwrap_or(0.), 1e-3);
        number(frame.pace.get(i).copied().unwrap_or(0.), 1e-2);
        if let Some(cut) = frame.cut.get(i).and_then(|&c| frame.cuts.get(c as usize)) {
            number(cut.position.max(-1e9), 1e-3);
        }
        let marked = view.highlight > 0 && frame.label.get(i) == Some(&view.highlight);
        number(if marked { view.highlight_strength } else { 0. }, 1e-3);
        i.hash(&mut hash);
        let state = hash.finish();

        let own = part.reach.bounds(&frame.joints);
        let grow = |b: Bounds, by: f32| Bounds { min: b.min - v3(by, by, by), max: b.max + v3(by, by, by) };
        let mut touched = vec![false; tiles.len()];
        let mut touch = |b: Bounds, margin: f32| {
            let (rect, inside) = seen(b);
            // Near the edge it can still shade what is in the picture.
            if inside || margin > 0. {
                tiles_of(widen(rect, margin, size), grid, side).for_each(|t| touched[t] = true);
            }
        };
        touch(own, if has_body(part.kind) && opacity >= FIRM { reach(own) } else { 0. });
        if has_body(part.kind) && opacity >= FAINT
            && let Some(lamp) = lamp
        {
            // Its shadow: the part, moved away from the lamp in steps until it has left the scene.
            let all = grow(Bounds { min: lamp.min, max: lamp.max }, EDGE);
            let step = ((own.max - own.min).len() * 0.25).max(4.);
            let mut from = grow(own, EDGE);
            while overlap(from, all) {
                let to = Bounds { min: from.min - lamp.toward * step, max: from.max - lamp.toward * step };
                if let Some(b) = common(from.union(to), all) {
                    touch(b, 0.);
                }
                from = to;
            }
        }
        for (tile, touched) in tiles.iter_mut().zip(touched) {
            if touched {
                *tile = (*tile).rotate_left(7) ^ state;
            }
        }
    }
    // Chips and drops are small and anywhere: each moment is its own.
    for m in &frame.motes {
        let r = m.size + m.velocity.len() * 0.03 + 1.;
        let b = Bounds { min: m.at - v3(r, r, r), max: m.at + v3(r, r, r) };
        let (rect, inside) = seen(b);
        if inside {
            let state = m.at.arr().iter().fold(m.age.to_bits() as u64, |h, v| h.rotate_left(17) ^ u64::from(v.to_bits()));
            tiles_of(rect, grid, side).for_each(|t| tiles[t] = tiles[t].rotate_left(5) ^ state);
        }
    }
    tiles
}
fn overlap(a: Bounds, b: Bounds) -> bool {
    common(a, b).is_some()
}
fn common(a: Bounds, b: Bounds) -> Option<Bounds> {
    let (min, max) = (a.min.max(b.min), a.max.min(b.max));
    (min.x < max.x && min.y < max.y && min.z < max.z).then_some(Bounds { min, max })
}
fn widen([x, y, w, h]: Rect, by: f32, size: [u32; 2]) -> Rect {
    let by = by.ceil() as u32;
    let (l, t) = (x.saturating_sub(by), y.saturating_sub(by));
    [l, t, (x + w + by).min(size[0]) - l, (y + h + by).min(size[1]) - t]
}
