//! What a picture needs, as a list of bounded pieces of work. No GPU calls here.
use super::pipelines::Post;
use super::pose::Bounds;
use super::targets::{BLOOM, Shape};
use super::{Quality, Slice};
use crate::format::Surface;
use crate::math::V3;
use std::ops::Range;

pub const OVERLAY: u32 = Surface::Overlay as u32;
/// Always drawn see-through.
pub const FLUID: u32 = Surface::Fluid as u32;
/// Throws a shadow and darkens its surroundings.
pub fn has_body(kind: u32) -> bool {
    kind != OVERLAY && kind != FLUID
}
/// A part this solid is drawn without blending.
pub const SOLID: f32 = 0.997;
pub const HIDDEN: f32 = 0.004;
/// Fainter parts throw no shadow. Above it the shadow grows with the opacity: `covered` in
/// `depth.wgsl` starts at the same value.
pub const FAINT: f32 = 0.5;
/// Parts from this opacity on take part in ambient occlusion, which cannot draw a part by halves.
/// Their own share of it grows from zero here: see `near` in `lit.wgsl`.
pub const FIRM: f32 = 0.8;

pub type Rect = [u32; 4];
#[derive(Clone, Debug)]
pub struct Draw {
    pub part: u32,
    pub kind: u32,
    pub material: u32,
    pub index: Range<u32>,
    pub vertex: i32,
    pub cut: bool,
    pub fading: bool,
    pub opacity: f32,
    /// See-through parts of one group show only their nearest surface.
    pub group: usize,
    /// Pixels the part may cover: x, y, width, height.
    pub rect: Rect,
    pub in_view: bool,
    pub in_light: bool,
    pub distance: f32,
}
#[derive(Clone, Debug)]
pub enum Work {
    /// `rest`: into the map of the parts that rest.
    Shadow { draws: Vec<Draw>, first: bool, last: bool, rest: bool },
    /// The map of the resting parts becomes the start of the map.
    ShadowCopy,
    Normals { draws: Vec<Draw>, first: bool },
    /// A filter at half size.
    Screen { pass: Post, tile: Rect, first: bool },
    Bloom { shrink: bool, level: usize },
    Depth { draws: Vec<Draw>, first: bool },
    /// Shades some tiles. `whole` also draws the depth, in the same pass.
    Main { tiles: Vec<Rect>, whole: bool, first: bool, last: bool },
    Ids,
    /// Writes the canvas: running average, picture and depth.
    Finish { refine: bool },
}

/// Cuts draws into groups of at most `limit` triangles, splitting large parts.
pub fn batches(draws: &[Draw], limit: Option<u32>) -> Vec<Vec<Draw>> {
    let Some(limit) = limit.map(|l| l.max(100) * 3) else {
        return vec![draws.to_vec()];
    };
    let mut out = vec![vec![]];
    let mut left = limit;
    for d in draws {
        let mut from = d.index.start;
        while from < d.index.end {
            if left == 0 {
                out.push(vec![]);
                left = limit;
            }
            let n = left.min(d.index.end - from);
            out.last_mut().unwrap().push(Draw { index: from..from + n, ..d.clone() });
            from += n;
            left -= n;
        }
    }
    out
}
pub fn tiles(size: [u32; 2], pixels: Option<u32>) -> Vec<Rect> {
    let Some(pixels) = pixels else {
        return vec![[0, 0, size[0], size[1]]];
    };
    let side = (pixels.max(4096) as f32).sqrt();
    let count = size.map(|v| (v as f32 / side).ceil().max(1.) as u32);
    let edge = |i: u32, axis: usize| size[axis] * i / count[axis];
    (0..count[0] * count[1])
        .map(|i| {
            let (x, y) = (i % count[0], i / count[0]);
            let (l, t) = (edge(x, 0), edge(y, 1));
            [l, t, edge(x + 1, 0) - l, edge(y + 1, 1) - t]
        })
        .filter(|r| r[2] > 0 && r[3] > 0)
        .collect()
}
pub fn overlaps(a: Rect, b: Rect) -> bool {
    a[0] < b[0] + b[2] && b[0] < a[0] + a[2] && a[1] < b[1] + b[3] && b[1] < a[1] + a[3]
}

/// Tiles of `side` pixels, in a grid of so many, that a rectangle touches.
pub fn tiles_of([x, y, w, h]: Rect, grid: [u32; 2], side: u32) -> impl Iterator<Item = usize> {
    let columns = x / side..(x + w).div_ceil(side).min(grid[0]);
    let rows = y / side..(y + h).div_ceil(side).min(grid[1]);
    rows.flat_map(move |r| columns.clone().map(move |c| (r * grid[0] + c) as usize))
}
/// Few rectangles that cover the chosen tiles exactly: runs in a row, joined over equal rows.
pub fn join_tiles(chosen: &[bool], grid: [u32; 2], side: u32, size: [u32; 2]) -> Vec<Rect> {
    let mut out: Vec<Rect> = vec![];
    let mut open: Vec<usize> = vec![];
    for y in 0..grid[1] {
        let mut now = vec![];
        let mut x = 0;
        while x < grid[0] {
            let from = x;
            while x < grid[0] && chosen[(y * grid[0] + x) as usize] {
                x += 1;
            }
            if x == from {
                x += 1;
                continue;
            }
            let (l, r) = (from * side, (x * side).min(size[0]));
            let (t, b) = (y * side, ((y + 1) * side).min(size[1]));
            match open.iter().find(|&&i| out[i][0] == l && out[i][2] == r - l) {
                Some(&i) => {
                    out[i][3] = b - out[i][1];
                    now.push(i);
                }
                None => {
                    out.push([l, t, r - l, b - t]);
                    now.push(out.len() - 1);
                }
            }
        }
        open = now;
    }
    out
}

/// Orders see-through parts from back to front. Parts of the same material and opacity belong
/// together, like the pieces of the skin, and count as one surface.
pub fn group_ghosts(ghosts: &mut [Draw]) {
    let same = |a: &Draw, b: &Draw| a.material == b.material && (a.opacity - b.opacity).abs() < 1e-3;
    let nearest: Vec<f32> = ghosts
        .iter()
        .map(|a| ghosts.iter().filter(|b| same(a, b)).map(|b| b.distance).fold(f32::MAX, f32::min))
        .collect();
    for (i, near) in nearest.into_iter().enumerate() {
        ghosts[i].group = ghosts.iter().position(|b| same(&ghosts[i], b)).unwrap();
        ghosts[i].distance = near;
    }
    ghosts.sort_by(|a, b| b.distance.total_cmp(&a.distance).then(a.group.cmp(&b.group)));
}

/// Pixels a box may cover, and whether any of it is in the picture.
pub fn cover(b: Bounds, eye: V3, [right, up, back]: [V3; 3], tan: [f32; 2], near: f32, size: [u32; 2]) -> (Rect, bool) {
    let full = [0, 0, size[0], size[1]];
    let (mut lo, mut hi, mut behind) = ([f32::MAX; 2], [f32::MIN; 2], 0);
    for c in b.corners() {
        let d = c - eye;
        let depth = -d.dot(back);
        if depth < near {
            behind += 1;
            continue;
        }
        let p = [d.dot(right) / (depth * tan[0]), -d.dot(up) / (depth * tan[1])];
        for k in 0..2 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    match behind {
        0 => {}
        8 => return (full, false),
        _ => return (full, true),
    }
    if lo[0] > 1. || lo[1] > 1. || hi[0] < -1. || hi[1] < -1. {
        return (full, false);
    }
    let pixel = |v: f32, k: usize| ((v * 0.5 + 0.5) * size[k] as f32).clamp(0., size[k] as f32);
    let (x, y) = ((pixel(lo[0], 0) - 2.).max(0.) as u32, (pixel(lo[1], 1) - 2.).max(0.) as u32);
    let right = (pixel(hi[0], 0).ceil() as u32 + 2).min(size[0]);
    let bottom = (pixel(hi[1], 1).ceil() as u32 + 2).min(size[1]);
    ([x, y, right - x, bottom - y], true)
}

/// What one step of a job will do. Its cost grows with `pixels` and, where parts are drawn, with
/// `triangles`; each pass has its own rate, which a caller can learn from measured steps.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Piece {
    pub pass: &'static str,
    /// Pixels shaded, at most.
    pub pixels: u32,
    pub triangles: u32,
    /// Samples per pixel at edges.
    pub samples: u32,
}
/// How the shadow map is made.
#[derive(Clone, Copy)]
pub enum Shadows<'a> {
    /// It is there already.
    Ready,
    All,
    /// `resting`: draw the map of the resting parts first. `rests`: which parts are in it.
    Split { resting: bool, rests: &'a dyn Fn(u32) -> bool },
}
/// Everything the planner looks at.
pub struct Order<'a> {
    pub solid: &'a [Draw],
    pub ghosts: &'a [Draw],
    pub shape: Shape,
    pub quality: Quality,
    pub slice: Option<Slice>,
    /// The shadow map must be drawn.
    pub shadow: Shadows<'a>,
    /// Only these rectangles of the picture are new. Everything else is still in the targets.
    pub only: Option<&'a [Rect]>,
    pub ids: bool,
    pub refine: bool,
}
impl Order<'_> {
    pub fn work(&self) -> Vec<Work> {
        let shape = self.shape;
        let triangles = self.slice.map(|s| s.triangles);
        let pixels = self.slice.map(|s| s.pixels);
        // A full-screen filter costs far less per pixel than lighting a surface.
        let light_pixels = pixels.map(|p| p.saturating_mul(4));
        let mut work = vec![];
        let all = |from: f32| {
            self.solid.iter().chain(self.ghosts).filter(move |d| d.opacity >= from && has_body(d.kind))
        };
        let cast = |work: &mut Vec<Work>, draws: Vec<Draw>, clear: bool, end: bool, rest: bool| {
            let parts = batches(&draws, triangles);
            let last = parts.len() - 1;
            work.extend(parts.into_iter().enumerate().map(|(i, draws)| Work::Shadow { draws, first: clear && i == 0, last: end && i == last, rest }));
        };
        let casters = all(FAINT).filter(|d| d.in_light).cloned();
        match self.shadow {
            Shadows::Ready => {}
            Shadows::All => cast(&mut work, casters.collect(), true, true, false),
            Shadows::Split { resting, rests } => {
                let (still, moving): (Vec<Draw>, Vec<Draw>) = casters.partition(|d| rests(d.part));
                if resting {
                    cast(&mut work, still, true, true, true);
                }
                work.push(Work::ShadowCopy);
                cast(&mut work, moving, false, true, false);
            }
        }
        // Around new tiles nothing else needs its depth again.
        let region = self.only.map(|r| {
            let edge = |k: usize| (r.iter().map(|r| r[k]).min().unwrap_or(0), r.iter().map(|r| r[k] + r[k + 2]).max().unwrap_or(0));
            let ((l, r_), (t, b)) = (edge(0), edge(1));
            [l, t, r_ - l, b - t]
        });
        let here = |d: &Draw| d.in_view && region.is_none_or(|r| overlaps(r, d.rect));
        let seen: Vec<Draw> = all(FIRM).filter(|d| here(d)).cloned().collect();
        for (i, draws) in batches(&seen, triangles).into_iter().enumerate() {
            work.push(Work::Normals { draws, first: i == 0 });
        }
        let half = shape.size.map(|v| v.div_ceil(2));
        let screen = |work: &mut Vec<Work>, pass| {
            for (i, tile) in tiles(half, light_pixels).into_iter().enumerate() {
                work.push(Work::Screen { pass, tile, first: i == 0 });
            }
        };
        match self.only {
            None => {
                screen(&mut work, Post::Occlusion);
                screen(&mut work, Post::OcclusionBlur);
            }
            // The second one looks at its neighbours, and shading at those of its result.
            Some(rects) => {
                for (pass, edge) in [(Post::Occlusion, 8), (Post::OcclusionBlur, 4)] {
                    work.extend(rects.iter().map(|&[x, y, w, h]| {
                        let (l, t) = ((x / 2).saturating_sub(edge), (y / 2).saturating_sub(edge));
                        let (r, b) = (((x + w).div_ceil(2) + edge).min(half[0]), ((y + h).div_ceil(2) + edge).min(half[1]));
                        Work::Screen { pass, tile: [l, t, r - l, b - t], first: false }
                    }));
                }
            }
        }
        let whole = self.slice.is_none() && self.only.is_none();
        if !whole {
            let front: Vec<Draw> = self.solid.iter().filter(|d| here(d)).cloned().collect();
            for (i, draws) in batches(&front, triangles).into_iter().enumerate() {
                work.push(Work::Depth { draws, first: i == 0 });
            }
        }
        let areas: Vec<Vec<Rect>> = match self.only {
            None => tiles(shape.size, pixels).into_iter().map(|t| vec![t]).collect(),
            Some(rects) => {
                // Small ones together, large ones in pieces.
                let mut out: Vec<Vec<Rect>> = vec![vec![]];
                let most = pixels.unwrap_or(u32::MAX);
                let mut room = most;
                for &[x, y, w, h] in rects {
                    for [tx, ty, tw, th] in tiles([w, h], pixels) {
                        if tw * th > room && !out.last().unwrap().is_empty() {
                            out.push(vec![]);
                            room = most;
                        }
                        out.last_mut().unwrap().push([x + tx, y + ty, tw, th]);
                        room = room.saturating_sub(tw * th);
                    }
                }
                out
            }
        };
        let last = areas.len() - 1;
        for (i, tiles) in areas.into_iter().enumerate() {
            work.push(Work::Main { tiles, whole, first: i == 0 && self.only.is_none(), last: i == last });
        }
        if self.quality.counts.scatter {
            screen(&mut work, Post::SoftenX);
            screen(&mut work, Post::SoftenY);
        }
        if self.quality.bloom {
            work.extend((0..BLOOM).map(|level| Work::Bloom { shrink: true, level }));
            work.extend((0..BLOOM - 1).rev().map(|level| Work::Bloom { shrink: false, level }));
        }
        if self.ids {
            work.push(Work::Ids);
        }
        // The canvas changes only here, so a job can be dropped at any time before.
        work.push(Work::Finish { refine: self.refine });
        work
    }
    pub fn piece(&self, work: &Work) -> Piece {
        let area = |r: &Rect| r[2] * r[3];
        let all = |size: [u32; 2]| size[0] * size[1];
        let count = |draws: &[Draw]| draws.iter().map(|d| d.index.len() as u32 / 3).sum::<u32>();
        let (pixels, triangles, samples) = match work {
            Work::Shadow { draws, .. } | Work::Normals { draws, .. } => (0, count(draws), 1),
            Work::Depth { draws, .. } => (0, count(draws), self.shape.samples),
            Work::Screen { tile, .. } => (area(tile), 0, 1),
            Work::Bloom { level, .. } => (all(self.shape.size) >> (2 * level + 4), 0, 1),
            Work::ShadowCopy => (0, 0, 1),
            Work::Main { tiles, whole, .. } => {
                let drawn = |draws: &[Draw], times: u32| {
                    let count = |t: &Rect| draws.iter().filter(|d| d.in_view && overlaps(d.rect, *t)).map(|d| d.index.len() as u32 / 3).sum::<u32>();
                    tiles.iter().map(count).sum::<u32>() * times
                };
                // Depth first where it is in the same pass; always for see-through parts.
                let triangles = drawn(self.solid, 1 + *whole as u32) + drawn(self.ghosts, 2);
                (tiles.iter().map(area).sum(), triangles, self.shape.samples)
            }
            Work::Ids => (all(self.shape.ids), count(self.solid), 1),
            Work::Finish { .. } => (all(self.shape.output), 0, 1),
        };
        Piece { pass: work.name(), pixels, triangles, samples }
    }
}
impl Work {
    pub fn name(&self) -> &'static str {
        match self {
            Work::Shadow { .. } => "shadow",
            Work::ShadowCopy => "shadow copy",
            Work::Normals { .. } => "normals",
            Work::Depth { .. } => "depth",
            Work::Main { .. } => "main",
            Work::Bloom { .. } => "bloom",
            Work::Ids => "ids",
            Work::Finish { .. } => "finish",
            Work::Screen { pass: Post::Occlusion, .. } => "occlusion",
            Work::Screen { pass: Post::OcclusionBlur, .. } => "occlusion blur",
            Work::Screen { .. } => "diffusion",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::v3;
    fn draw(part: u32, from: u32, to: u32) -> Draw {
        Draw {
            part,
            kind: 0,
            material: 0,
            index: from..to,
            vertex: 0,
            cut: false,
            fading: false,
            opacity: 1.,
            group: 0,
            rect: [0, 0, 10, 10],
            in_view: true,
            in_light: true,
            distance: 0.,
        }
    }
    #[test]
    fn batches_respect_the_limit_and_lose_nothing() {
        let draws = [draw(0, 0, 900), draw(1, 900, 930), draw(2, 930, 4500)];
        let out = batches(&draws, Some(200));
        let sizes: Vec<u32> = out.iter().map(|b| b.iter().map(|d| d.index.len() as u32 / 3).sum()).collect();
        assert!(sizes.iter().all(|&s| s <= 200), "{sizes:?}");
        assert_eq!(sizes.iter().sum::<u32>(), 1500);
        assert_eq!(batches(&draws, None).len(), 1);
        assert_eq!(batches(&[], Some(200)).len(), 1, "an empty pass still clears its target");
    }
    #[test]
    fn tiles_cover_every_pixel_once() {
        for (size, pixels) in [([1920, 1080], 200_000), ([901, 1601], 50_000), ([7, 3], 10)] {
            let t = tiles(size, Some(pixels));
            assert_eq!(t.iter().map(|r| r[2] * r[3]).sum::<u32>(), size[0] * size[1]);
            assert!(t.iter().all(|r| r[2] * r[3] <= pixels.max(4096) + size[0] + size[1]));
            assert!(t.iter().enumerate().all(|(i, a)| t[..i].iter().all(|b| !overlaps(*a, *b))));
        }
    }
    #[test]
    fn every_piece_stays_within_the_slice_and_the_canvas_is_written_last() {
        let solid = [draw(0, 0, 30_000), draw(1, 30_000, 36_000)].map(|d| Draw { rect: [0, 0, 1280, 720], ..d });
        let slice = Slice { triangles: 4_000, pixels: 60_000 };
        let quality = Quality::DESKTOP;
        let order = |slice| Order {
            solid: &solid,
            ghosts: &[],
            shape: Shape::new([1280, 720], &quality),
            quality,
            slice,
            shadow: Shadows::All,
            only: None,
            ids: true,
            refine: false,
        };
        let sliced = order(Some(slice));
        let work = sliced.work();
        for piece in work.iter().map(|w| sliced.piece(w)) {
            match piece.pass {
                "shadow" | "normals" | "depth" => assert!(piece.triangles <= slice.triangles, "{piece:?}"),
                "main" => assert!(piece.pixels <= slice.pixels + 2_000, "{piece:?}"),
                "occlusion" | "occlusion blur" | "diffusion" => assert!(piece.pixels <= slice.pixels * 4 + 4_000, "{piece:?}"),
                _ => {}
            }
        }
        let lit: u32 = work.iter().map(|w| sliced.piece(w)).filter(|p| p.pass == "main").map(|p| p.pixels).sum();
        assert_eq!(lit, 1280 * 720);
        assert!(matches!(work.last(), Some(Work::Finish { .. })));
        assert_eq!(work.iter().filter(|w| matches!(w, Work::Finish { .. })).count(), 1);
        // The same total work, whole or in slices.
        let whole = order(None);
        let sum = |o: &Order, pass: &str| -> u32 {
            o.work().iter().map(|w| o.piece(w)).filter(|p| p.pass == pass).map(|p| p.triangles + p.pixels).sum()
        };
        for pass in ["shadow", "normals", "occlusion", "diffusion", "finish"] {
            assert_eq!(sum(&whole, pass), sum(&sliced, pass), "{pass}");
        }
        assert!(Order { shadow: Shadows::Ready, ..order(None) }.work().iter().all(|w| w.name() != "shadow"));
    }
    #[test]
    fn joined_tiles_cover_the_chosen_ones_and_no_others() {
        let (grid, side, size) = ([7, 5], 64, [430, 300]);
        for seed in 0..200u32 {
            let chosen: Vec<bool> = (0..35).map(|i| (seed.wrapping_mul(2_654_435_761).rotate_left(i) ^ (i * seed)) & 3 == 0).collect();
            let rects = join_tiles(&chosen, grid, side, size);
            assert!(rects.iter().enumerate().all(|(i, a)| rects[..i].iter().all(|b| !overlaps(*a, *b))));
            let mut covered = vec![false; 35];
            rects.iter().for_each(|&r| tiles_of(r, grid, side).for_each(|t| covered[t] = true));
            assert_eq!(covered, chosen, "{rects:?}");
        }
        assert_eq!(join_tiles(&[true; 35], grid, side, size), [[0, 0, 430, 300]]);
    }
    #[test]
    fn a_picture_with_few_new_tiles_does_little() {
        let solid = [Draw { rect: [0, 0, 100, 100], ..draw(0, 0, 30_000) }, Draw { rect: [600, 300, 200, 200], ..draw(1, 30_000, 36_000) }];
        let quality = Quality::DESKTOP;
        let rects = [[640, 320, 64, 64], [704, 320, 64, 128]];
        let order = Order {
            solid: &solid,
            ghosts: &[],
            shape: Shape::new([1280, 720], &quality),
            quality,
            slice: None,
            shadow: Shadows::Split { resting: false, rests: &|part| part == 0 },
            only: Some(&rects),
            ids: false,
            refine: false,
        };
        let work = order.work();
        let sum = |pass: &str| work.iter().map(|w| order.piece(w)).filter(|p| p.pass == pass).fold([0, 0], |s, p| [s[0] + p.triangles, s[1] + p.pixels]);
        assert_eq!(sum("shadow"), [2_000, 0], "only what moves");
        assert_eq!(sum("depth"), [2_000, 0], "only what is there");
        assert_eq!(sum("main")[1], 64 * 64 + 64 * 128);
        // Half size, and eight pixels around each rectangle.
        assert_eq!(sum("occlusion")[1], 48 * 48 + 48 * 80);
    }
    #[test]
    fn see_through_parts_of_one_kind_form_one_layer() {
        let ghost = |part, material, distance| Draw { material, distance, opacity: 0.2, ..draw(part, 0, 3) };
        // Two pieces of skin, one near and one far, around a muscle.
        let mut g = [ghost(0, 7, 100.), ghost(1, 3, 150.), ghost(2, 7, 300.)];
        group_ghosts(&mut g);
        assert_eq!(g.each_ref().map(|d| d.part), [1, 0, 2], "muscle first, then all of the skin");
        assert_eq!(g[1].group, g[2].group);
        assert_ne!(g[0].group, g[1].group);
    }
    #[test]
    fn a_box_knows_where_it_is_on_screen() {
        let axes = [V3::X, V3::Y, V3::Z];
        let at = |c: V3, r: f32| {
            let half = v3(r, r, r);
            cover(Bounds { min: c - half, max: c + half }, v3(0., 0., 100.), axes, [0.5, 0.5], 1., [1000, 1000])
        };
        let (rect, seen) = at(V3::ZERO, 5.);
        assert!(seen && rect[0] > 420 && rect[0] < 450 && rect[2] < 160, "{rect:?}");
        assert!(!at(v3(200., 0., 0.), 5.).1);
        assert!(!at(v3(0., 0., 200.), 5.).1, "behind the camera");
        assert!(at(v3(0., 0., 100.), 5.).1, "around the camera");
    }
}
