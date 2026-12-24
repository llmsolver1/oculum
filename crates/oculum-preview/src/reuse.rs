//! How much of a guide's picture is new from one moment to the next, while nobody turns the view.
//! Counted on the CPU from the moved vertices, without drawing: what a renderer could keep if it
//! kept finished tiles, and what it would have to store to keep a whole step.
use oculum_scene::format::VERTEX_BYTES;
use oculum_scene::gpu;
use oculum_scene::math::v3;
use oculum_scene::{Frame, Scene, Script, V3};

/// Pixels of a cell of the coarse depth picture.
const CELL: usize = 8;
/// Pictures a second that a step is shown with.
const RATE: f32 = 24.;
/// Moments a second that are looked at, each together with the one after it.
const LOOKS: f32 = 4.;
/// Triangles of a group that moves together.
const GROUP: usize = 128;
/// Movement in mm that is not seen.
const STILL: f32 = 0.02;

struct Point {
    at: V3,
    joints: [u8; 4],
    weights: [f32; 4],
}
struct Group {
    part: usize,
    points: std::ops::Range<usize>,
    joints: Vec<u8>,
}
struct Model {
    points: Vec<Point>,
    groups: Vec<Group>,
}
fn model(scene: &Scene) -> Model {
    let (mut points, mut groups) = (vec![], vec![]);
    for (part, p) in scene.parts.iter().enumerate() {
        let size = p.max - p.min;
        let corner = |i: u32| {
            let v = &scene.vertices[(p.first_vertex + i) as usize * VERTEX_BYTES..][..VERTEX_BYTES];
            let at = |o: usize| f32::from(u16::from_le_bytes([v[o], v[o + 1]])) / 65535.;
            Point {
                at: p.min + v3(size.x * at(0), size.y * at(2), size.z * at(4)),
                joints: std::array::from_fn(|k| v[16 + k]),
                weights: std::array::from_fn(|k| f32::from(v[20 + k]) / 255.),
            }
        };
        let indices = &scene.indices[p.first_index as usize..][..p.indices as usize];
        for run in indices.chunks(GROUP * 3) {
            let from = points.len();
            let mut joints = vec![];
            for t in run.as_chunks::<3>().0 {
                // The middle of each triangle and one corner: dense enough for cells of some pixels.
                let c = t.map(corner);
                for q in &c {
                    joints.extend(q.joints.iter().zip(q.weights).filter(|w| w.1 > 0.).map(|w| *w.0));
                }
                let [a, b, d] = c;
                points.push(Point { at: (a.at + b.at + d.at) * (1. / 3.), joints: a.joints, weights: a.weights });
                points.push(b);
            }
            joints.sort_unstable();
            joints.dedup();
            groups.push(Group { part, points: from..points.len(), joints });
        }
    }
    Model { points, groups }
}

/// Everything of a group that a picture depends on, apart from its shape.
fn state(f: &Frame, part: usize) -> [f32; 3] {
    let cut = f.cut.get(part).and_then(|&c| f.cuts.get(c as usize)).map_or(0., |c| c.position.max(-1e6));
    [f.opacity[part], cut, f.flow[part]]
}

/// Shares of the picture's tiles that are new.
#[derive(Clone, Copy, Default)]
struct New {
    own: f32,
    shadow: f32,
    occlusion: f32,
    blur: f32,
    triangles: f32,
}
struct Look<'a> {
    scene: &'a Scene,
    model: &'a Model,
    size: [usize; 2],
    tile: usize,
    /// Direction to the lamp, fixed in the scene.
    lamp: V3,
}
impl Look<'_> {
    /// Also gives the depths of the first moment, at half size as the renderer has them.
    fn compare(&self, a: &Frame, b: &Frame) -> (New, Vec<f32>) {
        let [w, h] = self.size.map(|v| v.div_ceil(CELL));
        let moved: Vec<bool> = a
            .joints
            .iter()
            .zip(&b.joints)
            .map(|(p, q)| [V3::ZERO, v3(200., 0., 0.), v3(0., 200., 0.), v3(0., 0., 200.)].iter().any(|c| (p.apply(*c) - q.apply(*c)).len() > STILL))
            .collect();
        let camera = &b.camera;
        let aspect = self.size[0] as f32 / self.size[1] as f32;
        let tan = (camera.fov.to_radians() * 0.5).tan();
        // Light space: across the lamp's direction in cells of 2 mm.
        let z = self.lamp;
        let x = V3::Y.cross(z).unit();
        let y = z.cross(x);
        const MM: f32 = 2.;
        const SIDE: i32 = 512;
        let place = |p: V3| {
            let d = p - camera.target;
            let (u, v) = ((d.dot(x) / MM) as i32 + SIDE / 2, (d.dot(y) / MM) as i32 + SIDE / 2);
            ((0..SIDE).contains(&u) && (0..SIDE).contains(&v)).then_some(((v * SIDE + u) as usize, d.dot(z)))
        };
        // Highest point towards the lamp of whatever changed, in either moment.
        let mut caster = vec![f32::MIN; (SIDE * SIDE) as usize];
        // Nearest surface in each cell: its distance, place, and whether it changed itself.
        let mut seen: [Vec<(f32, V3, bool)>; 2] = std::array::from_fn(|_| vec![(f32::MAX, V3::ZERO, false); w * h]);
        let (mut all, mut fresh) = (0, 0);
        for g in &self.model.groups {
            let shown = a.opacity[g.part].max(b.opacity[g.part]);
            if shown < 0.004 {
                continue;
            }
            let other = state(a, g.part).iter().zip(state(b, g.part)).any(|(p, q)| (p - q).abs() > 1e-3);
            let new = other || g.joints.iter().any(|&j| moved[j as usize]);
            all += g.points.len();
            fresh += if new { g.points.len() } else { 0 };
            for (f, seen) in [a, b].into_iter().zip(&mut seen) {
                if f.opacity[g.part] < 0.004 {
                    continue;
                }
                for q in &self.model.points[g.points.clone()] {
                    let mut p = V3::ZERO;
                    for (j, w) in q.joints.iter().zip(q.weights).filter(|w| w.1 > 0.) {
                        p = p + f.joints[*j as usize].apply(q.at) * w;
                    }
                    if new && f.opacity[g.part] >= 0.5 && let Some((i, high)) = place(p) {
                        caster[i] = caster[i].max(high);
                    }
                    let Some((at, depth)) = oculum_scene::gpu::ids::project(camera, aspect, p) else { continue };
                    if at.iter().all(|v| (0. ..1.).contains(v)) {
                        let i = (at[1] * h as f32) as usize * w + (at[0] * w as f32) as usize;
                        // What is seen through also belongs to its tile.
                        let through = f.opacity[g.part] < 0.997;
                        if through && new {
                            seen[i].2 = true;
                        } else if !through && depth < seen[i].0 {
                            seen[i] = (depth, p, new);
                        }
                    }
                }
            }
        }
        // Softness of a shadow's edge: some cells around.
        let shaded = |p: V3| {
            place(p).is_some_and(|(i, high)| {
                (-2..=2).any(|v: i32| (-2..=2).any(|u: i32| caster.get((i as i32 + v * SIDE + u).max(0) as usize).is_some_and(|c| *c > high + 1.)))
            })
        };
        let tiles = self.size.map(|v| v.div_ceil(self.tile));
        let count = tiles[0] * tiles[1];
        let (mut own, mut dark) = (vec![false; count], vec![false; count]);
        // Pixels for a mm, at the nearest changed place in each tile.
        let mut scale = vec![0f32; count];
        for cells in &seen {
            for (i, (depth, p, new)) in cells.iter().enumerate() {
                let t = (i / w * CELL / self.tile) * tiles[0] + i % w * CELL / self.tile;
                if *new {
                    own[t] = true;
                    if *depth < f32::MAX {
                        scale[t] = scale[t].max(self.size[1] as f32 * 0.5 / (tan * depth));
                    }
                } else if *depth < f32::MAX && shaded(*p) {
                    dark[t] = true;
                }
            }
        }
        let grow = |from: &[bool], reach: &dyn Fn(usize) -> f32| {
            let mut out = from.to_vec();
            for i in (0..count).filter(|&i| from[i]) {
                let r = (reach(i) / self.tile as f32).ceil() as i32;
                let (cx, cy) = ((i % tiles[0]) as i32, (i / tiles[0]) as i32);
                for y in (cy - r).max(0)..=(cy + r).min(tiles[1] as i32 - 1) {
                    for x in (cx - r).max(0)..=(cx + r).min(tiles[0] as i32 - 1) {
                        out[y as usize * tiles[0] + x as usize] = true;
                    }
                }
            }
            out
        };
        let share = |v: &[bool]| v.iter().filter(|v| **v).count() as f32 / count as f32;
        // As in `job.rs` and `post.wgsl`: the occlusion's radius, and 5 mm for the soft light.
        let radius = (tan * (camera.eye - camera.target).len() * 0.16).clamp(1.5, 30.);
        let with_shadow: Vec<bool> = own.iter().zip(&dark).map(|(a, b)| *a || *b).collect();
        let near = grow(&own, &|i| (radius * scale[i]).min(220.));
        let occluded: Vec<bool> = with_shadow.iter().zip(&near).map(|(a, b)| *a || *b).collect();
        let blurred = grow(&occluded, &|i| (5. * scale[i]).min(125.));
        let depth = {
            let half = self.size.map(|v| v.div_ceil(2));
            let cell = |i: usize| (i / half[0] * 2 / CELL) * w + i % half[0] * 2 / CELL;
            (0..half[0] * half[1]).map(|i| seen[0][cell(i)].0).map(|d| if d < f32::MAX { d } else { 0. }).collect()
        };
        (New { own: share(&own), shadow: share(&with_shadow), occlusion: share(&occluded), blur: share(&blurred), triangles: fresh as f32 / all.max(1) as f32 }, depth)
    }
}

pub fn run(scene: &Scene, script: &Script, (width, height): (u32, u32), tile: usize) {
    let model = model(scene);
    let size = [width as usize, height as usize];
    println!("{width}x{height}, tiles of {tile}, {} triangles in {} groups; shares of the tiles that change between two moments 1/{RATE:.0} s apart", scene.indices.len() / 3, model.groups.len());
    println!("{:<18}{:>7}{:>9}{:>9}{:>9}{:>9}{:>9}{:>9}{:>11}{:>10}{:>10}", "step", "s", "nothing", "camera", "own", "+shadow", "+corners", "+blur", "triangles", "to keep", "renderer");
    let (mut sum, mut time) = (New::default(), 0.);
    let (mut idle, mut turns) = (0., 0.);
    let shapes = gpu::reuse::Shapes::new(scene);
    for (i, step) in script.steps.iter().enumerate().filter(|s| s.1.seconds > 0.) {
        let c = step.camera_at(0.);
        let [right, up, back] = oculum_scene::gpu::ids::basis(&c);
        let look = Look { scene, model: &model, size, tile, lamp: (right * -0.60 + up * 0.70 + back * 0.68).unit() };
        let count = (step.seconds * LOOKS) as usize;
        let lamp = gpu::Lamp::of_step(&shapes, scene, script, i, width as f32 / height as f32);
        // What the renderer takes for new: it knows boxes, not pixels.
        let mut boxes = 0.;
        let (mut all, mut still, mut turning) = (New::default(), 0, 0);
        for k in 0..count {
            let t = (k as f32 + 0.5) / LOOKS;
            let [a, b] = [t, t + 1. / RATE].map(|t| script.frame(look.scene, i, t, None));
            let (new, depth) = if (a.camera.eye - b.camera.eye).len() + (a.camera.target - b.camera.target).len() > 1e-3 {
                turning += 1;
                (New { own: 1., shadow: 1., occlusion: 1., blur: 1., triangles: 1. }, vec![])
            } else {
                look.compare(&a, &b)
            };
            boxes += {
                let near = |f: &Frame, d: Option<&gpu::reuse::Depths>| gpu::reuse::facts(&shapes, f, &gpu::View { camera: f.camera, lamp: Some(lamp), ..Default::default() }, [width, height], tile as u32, d);
                if depth.is_empty() { 1. } else {
                    let depths = gpu::reuse::Depths::new(&depth, [width, height], tile as u32, &near(&a, None));
                    let (a, b) = (near(&a, Some(&depths)).tiles, near(&b, Some(&depths)).tiles);
                    a.iter().zip(&b).filter(|(a, b)| a != b).count() as f32 / a.len() as f32 }
            } / count as f32;
            still += usize::from(new.blur == 0.);
            for (sum, v) in [(&mut all.own, new.own), (&mut all.shadow, new.shadow), (&mut all.occlusion, new.occlusion), (&mut all.blur, new.blur), (&mut all.triangles, new.triangles)] {
                *sum += v / count as f32;
            }
        }
        let part = |n: usize| n as f32 / count as f32;
        // Finished tiles of 4 bytes a pixel: the first moment, then only what is new.
        let bytes = (width * height * 4) as f32 * (1. + all.blur * step.seconds * RATE);
        let p = |v: f32| format!("{:.0} %", v * 100.);
        println!(
            "{:<18}{:>7.1}{:>9}{:>9}{:>9}{:>9}{:>9}{:>9}{:>11}{:>7.0} MB{:>10}",
            step.key, step.seconds, p(part(still)), p(part(turning)), p(all.own), p(all.shadow), p(all.occlusion), p(all.blur), p(all.triangles), bytes / 1e6, p(boxes)
        );
        let s = step.seconds;
        time += s;
        idle += part(still) * s;
        turns += part(turning) * s;
        for (sum, v) in [(&mut sum.own, all.own), (&mut sum.shadow, all.shadow), (&mut sum.occlusion, all.occlusion), (&mut sum.blur, all.blur), (&mut sum.triangles, all.triangles)] {
            *sum += v * s;
        }
    }
    let p = |v: f32| format!("{:.0} %", v / time * 100.);
    println!("{:<18}{:>7.1}{:>9}{:>9}{:>9}{:>9}{:>9}{:>9}{:>11}", "all", time, p(idle), p(turns), p(sum.own), p(sum.shadow), p(sum.occlusion), p(sum.blur), p(sum.triangles));
}
