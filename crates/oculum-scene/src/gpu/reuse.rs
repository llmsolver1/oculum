//! What a tile of the picture depends on, and a lamp that stays where it is. No GPU calls.
//!
//! Which tiles still hold is not decided here: `oculum_stage::store` keeps the books.
use super::ids::basis;
use super::plan::{FAINT, FIRM, HIDDEN, Rect, SOLID, cover, has_body, tiles_of};
use super::pose::{Bounds, Reach};
use super::View;
use crate::format::{Scene, VERTEX_BYTES};
use crate::math::{V3, v3};
use crate::script::{Camera, Frame, Script};
use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::rc::Rc;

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
    pub fn of_step(shapes: &Shapes, scene: &Scene, script: &Script, step: usize, aspect: f32) -> Lamp {
        let s = &script.steps[step];
        let camera = s.camera_at(0.);
        let mut all = Bounds::NONE;
        // Four moments a second: what moves faster than that between them stays near.
        for i in 0..=(s.seconds * 4.).ceil() as u32 {
            let frame = script.frame(scene, step, i as f32 / 4., None);
            for (part, opacity) in shapes.parts.iter().zip(&frame.opacity) {
                if *opacity >= FAINT && has_body(part.kind) && !part.groups.is_empty() {
                    all = all.union(part.whole.bounds(&frame.joints));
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

/// Triangles of a group. Neighbours in the list are neighbours in space.
const GROUP: usize = 128;
/// Groups that throw one shadow together: a shadow is long, and its edge soft.
const CASTERS: usize = 6;
struct Shape {
    kind: u32,
    whole: Reach,
    /// Small pieces, each with the joints that move it.
    groups: Vec<Reach>,
    casters: Vec<Reach>,
}
/// Where the parts of a scene are, in small pieces, and which tiles they touched in the last poses.
pub struct Shapes {
    parts: Vec<Shape>,
    /// For the view with this number: what each part touches, by its state.
    known: RefCell<(u64, HashMap<(usize, u64), Rc<Touched>>)>,
}
/// Tiles that a part is in, and those that it can shade, each with the depths in mm where it does.
#[derive(Default)]
struct Touched {
    inside: Vec<u32>,
    shades: Vec<(u32, [f32; 2])>,
}
/// The boxes of what each joint moves of some vertices.
fn piece(scene: &Scene, part: usize, vertices: impl Iterator<Item = u32>) -> Reach {
    let p = &scene.parts[part];
    let size = p.max - p.min;
    let mut joints: Vec<(u8, V3, V3)> = vec![];
    for i in vertices {
        let v = &scene.vertices[(p.first_vertex + i) as usize * VERTEX_BYTES..][..VERTEX_BYTES];
        let at = |o: usize| f32::from(u16::from_le_bytes([v[o], v[o + 1]])) / 65535.;
        let place = p.min + v3(size.x * at(0), size.y * at(2), size.z * at(4));
        for k in (0..4).filter(|k| v[20 + k] > 0) {
            match joints.iter_mut().find(|j| j.0 == v[16 + k]) {
                Some(j) => (j.1, j.2) = (j.1.min(place), j.2.max(place)),
                None => joints.push((v[16 + k], place, place)),
            }
        }
    }
    Reach { joints, ..Default::default() }
}
impl Shapes {
    pub fn new(scene: &Scene) -> Shapes {
        let of = |(i, p): (usize, &crate::format::Part)| {
            let indices = &scene.indices[p.first_index as usize..][..p.indices as usize];
            let cut = |n: usize| indices.chunks(n * 3).map(|run| piece(scene, i, run.iter().copied())).collect();
            Shape { kind: scene.materials[p.material as usize].surface as u32, whole: piece(scene, i, indices.iter().copied()), groups: cut(GROUP), casters: cut(GROUP * CASTERS) }
        };
        Shapes { parts: scene.parts.iter().enumerate().map(of).collect(), known: Default::default() }
    }
}

/// Movement in mm below which a pose counts as the same.
pub const STILL: f32 = 0.005;
/// Reach of a shadow's soft edge in mm: the widest search in `lit.wgsl`, and the filter.
const EDGE: f32 = 14.;

/// How deep the surfaces of a finished picture lie in each tile. A shadow or a dark corner that
/// passes behind or in front of them changes nothing there.
#[derive(Clone, Debug, Default)]
pub struct Depths {
    /// Nearest and farthest surface in mm along the view; the nearest beyond the farthest where
    /// there is none.
    range: Vec<[f32; 2]>,
    /// The parts that were in each tile. With others in it, the depths say nothing any more.
    inside: Vec<u64>,
}
/// Half pixels between the samples of the depth picture can hide something this deep, in mm.
const BETWEEN: f32 = 3.;
impl Depths {
    /// `depth`: [`super::Canvas::depth`] of a picture of `size`, for which [`facts`] gave `tiles`.
    pub fn new(depth: &[f32], size: [u32; 2], side: u32, tiles: &Near) -> Depths {
        let grid = size.map(|v| v.div_ceil(side));
        let half = size.map(|v| v.div_ceil(2));
        let mut range = vec![[f32::MAX, f32::MIN]; (grid[0] * grid[1]) as usize];
        for (i, d) in depth.iter().enumerate().filter(|d| *d.1 > 0.) {
            let (x, y) = (i as u32 % half[0], i as u32 / half[0]);
            // Samples at a border speak for both sides.
            for (px, py) in [(x * 2, y * 2), (x * 2 + 2, y * 2 + 2), ((x * 2).saturating_sub(2), (y * 2).saturating_sub(2))] {
                let (c, r) = ((px / side).min(grid[0] - 1), (py / side).min(grid[1] - 1));
                let t = &mut range[(r * grid[0] + c) as usize];
                *t = [t[0].min(d - BETWEEN), t[1].max(d + BETWEEN)];
            }
        }
        Depths { range, inside: tiles.inside.clone() }
    }
}
/// What [`facts`] finds out.
#[derive(Clone, Debug, Default)]
pub struct Near {
    /// Whatever can change the pixels of a tile.
    pub tiles: Vec<u64>,
    /// Only the parts that are in it.
    inside: Vec<u64>,
}

/// One number for each tile of `side` pixels: whatever can change its pixels while camera, lamp and
/// quality stay. Equal numbers, equal pixels. Row by row from the top left.
/// `depths`: of any earlier picture with the same camera; it only saves work.
pub fn facts(shapes: &Shapes, frame: &Frame, view: &View, size: [u32; 2], side: u32, depths: Option<&Depths>) -> Near {
    let grid = size.map(|v| v.div_ceil(side));
    let count = (grid[0] * grid[1]) as usize;
    let mut near_by = Near { tiles: vec![0; count], inside: vec![0; count] };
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
    let mut known = shapes.known.borrow_mut();
    let place = {
        let mut hash = DefaultHasher::new();
        (format!("{camera:?} {lamp:?}"), size, side).hash(&mut hash);
        hash.finish()
    };
    if known.0 != place {
        *known = (place, HashMap::new());
    }
    let before = std::mem::take(&mut known.1);
    // Tiles with something see-through, and all that shades.
    let mut clear: Vec<u32> = vec![];
    let (mut open, mut shaders) = (vec![false; count], vec![]);
    for (i, part) in shapes.parts.iter().enumerate() {
        let opacity = frame.opacity.get(i).copied().unwrap_or(0.);
        if opacity < HIDDEN || part.groups.is_empty() {
            continue;
        }
        let mut hash = DefaultHasher::new();
        let mut number = |v: f32, step: f32| ((v / step).round() as i64).hash(&mut hash);
        for (j, min, max) in &part.whole.joints {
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

        let grow = |b: Bounds, by: f32| Bounds { min: b.min - v3(by, by, by), max: b.max + v3(by, by, by) };
        let depth_of = |b: Bounds| {
            let all = b.corners().map(|c| (camera.eye - c).dot(axes[2]));
            [all.into_iter().fold(f32::MAX, f32::min), all.into_iter().fold(f32::MIN, f32::max)]
        };
        let find = || {
            let mut inside = vec![false; count];
            // For each tile the depths of all that shades it, a few apart.
            let mut shades: HashMap<u32, Vec<[f32; 2]>> = HashMap::new();
            let mut shade = |b: Bounds, margin: f32, [near, far]: [f32; 2]| {
                let (rect, there) = seen(b);
                if !there && margin == 0. {
                    return;
                }
                for t in tiles_of(widen(rect, margin, size), grid, side) {
                    let list = shades.entry(t as u32).or_default();
                    match list.iter_mut().find(|d| d[0] <= far && near <= d[1]) {
                        Some(d) => *d = [d[0].min(near), d[1].max(far)],
                        None => list.push([near, far]),
                    }
                }
            };
            for group in &part.groups {
                let own = group.bounds(&frame.joints);
                let (rect, there) = seen(own);
                if there {
                    tiles_of(rect, grid, side).for_each(|t| inside[t] = true);
                }
                if has_body(part.kind) && opacity >= FIRM {
                    let [near, far] = depth_of(own);
                    shade(own, reach(own), [near - radius, far + radius]);
                }
            }
            if has_body(part.kind) && opacity >= FAINT
                && let Some(lamp) = lamp
            {
                // Its shadow: the part, moved away from the lamp in steps until it has left the scene.
                let all = grow(Bounds { min: lamp.min, max: lamp.max }, EDGE);
                for group in &part.casters {
                    let own = group.bounds(&frame.joints);
                    let step = ((own.max - own.min).len() * 0.25).max(4.);
                    let mut from = grow(own, EDGE);
                    while overlap(from, all) {
                        let to = Bounds { min: from.min - lamp.toward * step, max: from.max - lamp.toward * step };
                        if let Some(b) = common(from.union(to), all) {
                            shade(b, 0., depth_of(b));
                        }
                        from = to;
                    }
                }
            }
            Rc::new(Touched {
                inside: (0..count as u32).filter(|&t| inside[t as usize]).collect(),
                shades: shades.into_iter().flat_map(|(t, all)| all.into_iter().map(move |d| (t, d))).collect(),
            })
        };
        // A part that rests is looked up, not worked out.
        let touched = before.get(&(i, state)).cloned().unwrap_or_else(find);
        for &t in &touched.inside {
            let v = &mut near_by.inside[t as usize];
            *v = v.rotate_left(7) ^ state;
        }
        // What is seen through is in no depth picture, but it can be shaded.
        if opacity < SOLID || part.kind == super::plan::FLUID {
            clear.extend(&touched.inside);
        }
        shaders.push((state, touched.clone()));
        known.1.insert((i, state), touched);
    }
    near_by.tiles.clone_from(&near_by.inside);
    for t in clear {
        open[t as usize] = true;
    }
    for (state, touched) in shaders {
        let mut last = u32::MAX;
        for &(t, [near, far]) in &touched.shades {
            let i = t as usize;
            let hits = open[i] || depths.is_none_or(|d| d.inside[i] != near_by.inside[i] || near <= d.range[i][1] && d.range[i][0] <= far);
            if hits && last != t {
                last = t;
                near_by.tiles[i] = near_by.tiles[i].wrapping_add(state.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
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
            for t in tiles_of(rect, grid, side) {
                near_by.tiles[t] = near_by.tiles[t].rotate_left(5) ^ state;
                near_by.inside[t] = near_by.inside[t].rotate_left(5) ^ state;
            }
        }
    }
    near_by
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
