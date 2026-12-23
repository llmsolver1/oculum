//! The small id picture: which part and label is visible where, and how deep. Pure functions on
//! the pixels that came back from the GPU.
use crate::math::{Affine, V3};
use crate::script::Camera;

/// Row 0 is the top of the picture.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct IdMap {
    pub width: u32,
    pub height: u32,
    /// Part index plus one in the low half, label (see `Frame::label`) in the high half.
    pub ids: Vec<u32>,
    /// Distance along the view direction in mm; 0 where nothing is visible.
    pub depth: Vec<f32>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    pub part: usize,
    /// Label index plus one, or 0.
    pub label: u32,
    pub depth: f32,
}

/// Where a label can point. Positions are fractions of the picture, origin at the top left.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    /// Label index plus one.
    pub label: u32,
    /// Visible pixels in the id picture, and as a fraction of the picture.
    pub pixels: u32,
    pub share: f32,
    /// A point well inside the visible area.
    pub anchor: [f32; 2],
    /// Distance from the anchor to the edge of the area, as a fraction of the picture height.
    pub room: f32,
    /// Left, top, right, bottom of the visible area.
    pub bounds: [f32; 4],
    pub depth: f32,
    pub part: usize,
}

impl IdMap {
    fn at(&self, x: i32, y: i32) -> u32 {
        if x < 0 || y < 0 || x >= self.width as i32 || y >= self.height as i32 {
            0
        } else {
            self.ids[(y as u32 * self.width + x as u32) as usize]
        }
    }
    /// What is visible at a fraction of the picture. A thin structure within `reach` pixels of
    /// the id picture is found too, so it can be tapped with a finger.
    pub fn pick(&self, x: f32, y: f32, reach: u32) -> Option<Hit> {
        let (cx, cy) = ((x * self.width as f32).floor() as i32, (y * self.height as f32).floor() as i32);
        let reach = reach as i32;
        let mut best: Option<(i32, Hit)> = None;
        for dy in -reach..=reach {
            for dx in -reach..=reach {
                let (id, d) = (self.at(cx + dx, cy + dy), dx * dx + dy * dy);
                if id & 0xffff != 0 && d <= reach * reach && best.is_none_or(|b| d < b.0) {
                    let i = ((cy + dy) as u32 * self.width + (cx + dx) as u32) as usize;
                    let hit = Hit { part: (id & 0xffff) as usize - 1, label: id >> 16, depth: self.depth[i] };
                    best = Some((d, hit));
                }
            }
        }
        best.map(|b| b.1)
    }
    /// Whether a point of a labelled surface can be seen: at a place of the picture (0..1), as deep
    /// as the surface there, give or take what it falls away between two pixels.
    pub fn shows(&self, label: u32, at: [f32; 2], depth: f32) -> bool {
        let (cx, cy) = ((at[0] * self.width as f32).floor() as i32, (at[1] * self.height as f32).floor() as i32);
        let near = (-1..=1).flat_map(|y| (-1..=1).map(move |x| (cx + x, cy + y))).filter(|&(x, y)| self.at(x, y) >> 16 == label && label != 0);
        let depths = near.map(|(x, y)| self.depth[(y as u32 * self.width + x as u32) as usize]);
        let (low, high) = depths.fold((f32::MAX, f32::MIN), |(l, h), d| (l.min(d), h.max(d)));
        let slack = (high - low).max(depth * 0.004);
        low <= high && depth <= high + slack && depth >= low - slack
    }
    /// One entry per visible label, in label order. `before` holds the anchors of the last
    /// picture: an old anchor is kept while it still has most of the best room, so labels do not
    /// jump while the picture moves.
    pub fn spots(&self, before: &[Spot]) -> Vec<Spot> {
        let (w, h) = (self.width as usize, self.height as usize);
        let room = self.room();
        let count = self.ids.iter().map(|id| id >> 16).max().unwrap_or(0) as usize;
        #[derive(Clone)]
        struct Tally {
            pixels: u32,
            best: usize,
            bounds: [usize; 4],
        }
        let mut tally = vec![Tally { pixels: 0, best: 0, bounds: [usize::MAX, usize::MAX, 0, 0] }; count + 1];
        for (i, id) in self.ids.iter().enumerate() {
            let t = &mut tally[(id >> 16) as usize];
            let (x, y) = (i % w, i / w);
            if t.pixels == 0 || room[i] > room[t.best] {
                t.best = i;
            }
            t.pixels += 1;
            t.bounds = [t.bounds[0].min(x), t.bounds[1].min(y), t.bounds[2].max(x), t.bounds[3].max(y)];
        }
        let place = |i: usize| [(i % w) as f32 + 0.5, (i / w) as f32 + 0.5];
        (1..=count)
            .filter(|&l| tally[l].pixels > 0)
            .map(|l| {
                let t = &tally[l];
                let mut at = t.best;
                if let Some(old) = before.iter().find(|s| s.label == l as u32) {
                    let x = ((old.anchor[0] * w as f32) as usize).min(w - 1);
                    let i = ((old.anchor[1] * h as f32) as usize).min(h - 1) * w + x;
                    if (self.ids[i] >> 16) as usize == l && room[i] >= 0.6 * room[at] {
                        at = i;
                    }
                }
                let [x, y] = place(at);
                let (fw, fh) = (w as f32, h as f32);
                Spot {
                    label: l as u32,
                    pixels: t.pixels,
                    share: t.pixels as f32 / (fw * fh),
                    anchor: [x / fw, y / fh],
                    room: room[at] / fh,
                    bounds: [
                        t.bounds[0] as f32 / fw,
                        t.bounds[1] as f32 / fh,
                        (t.bounds[2] + 1) as f32 / fw,
                        (t.bounds[3] + 1) as f32 / fh,
                    ],
                    depth: self.depth[at],
                    part: (self.ids[at] & 0xffff) as usize - 1,
                }
            })
            .collect()
    }
    /// Distance in pixels from each labelled pixel to the nearest pixel with another label.
    /// Two sweeps carrying the nearest outside pixel; the picture border counts as outside.
    fn room(&self) -> Vec<f32> {
        let (w, h) = (self.width as i32, self.height as i32);
        let index = |x: i32, y: i32| (y * w + x) as usize;
        let mut near: Vec<[i32; 2]> = vec![[i32::MAX; 2]; (w * h) as usize];
        let square = |[a, b]: [i32; 2], x: i32, y: i32| {
            if a == i32::MAX { i64::MAX } else { i64::from(a - x).pow(2) + i64::from(b - y).pow(2) }
        };
        for y in 0..h {
            for x in 0..w {
                let label = self.at(x, y) >> 16;
                for (dx, dy) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
                    let q = [x + dx, y + dy];
                    let outside = q[0] < 0 || q[1] < 0 || q[0] >= w || q[1] >= h;
                    if (outside || self.at(q[0], q[1]) >> 16 != label)
                        && square(q, x, y) < square(near[index(x, y)], x, y)
                    {
                        near[index(x, y)] = q;
                    }
                }
            }
        }
        let relax = |near: &mut Vec<[i32; 2]>, x: i32, y: i32, dx: i32, dy: i32| {
            let q = [x + dx, y + dy];
            if q[0] < 0 || q[1] < 0 || q[0] >= w || q[1] >= h || self.at(q[0], q[1]) >> 16 != self.at(x, y) >> 16 {
                return;
            }
            let other = near[index(q[0], q[1])];
            if square(other, x, y) < square(near[index(x, y)], x, y) {
                near[index(x, y)] = other;
            }
        };
        for _ in 0..2 {
            for y in 0..h {
                for x in 0..w {
                    for (dx, dy) in [(-1, 0), (-1, -1), (0, -1), (1, -1)] {
                        relax(&mut near, x, y, dx, dy);
                    }
                }
                for x in (0..w).rev() {
                    relax(&mut near, x, y, 1, 0);
                }
            }
            for y in (0..h).rev() {
                for x in (0..w).rev() {
                    for (dx, dy) in [(1, 0), (1, 1), (0, 1), (-1, 1)] {
                        relax(&mut near, x, y, dx, dy);
                    }
                }
                for x in 0..w {
                    relax(&mut near, x, y, -1, 0);
                }
            }
        }
        (0..w * h).map(|i| (square(near[i as usize], i % w, i / w) as f32).sqrt()).collect()
    }
}

/// A point fixed to a moving joint, so a leader line can follow it between id pictures.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Anchor {
    pub joint: usize,
    /// Position before the joint moves it.
    pub rest: V3,
}
impl Anchor {
    /// `joint` is the part's main joint, `joints` the pose the id picture was drawn with.
    pub fn new(spot: &Spot, camera: &Camera, aspect: f32, joint: usize, joints: &[Affine]) -> Anchor {
        let world = unproject(camera, aspect, spot.anchor, spot.depth);
        Anchor { joint, rest: joints[joint].undo(world) }
    }
    /// Picture position now, and the distance along the view direction. `None` behind the camera.
    pub fn place(&self, camera: &Camera, aspect: f32, joints: &[Affine]) -> Option<([f32; 2], f32)> {
        project(camera, aspect, joints[self.joint].apply(self.rest))
    }
}

/// Right, up and back of the camera.
pub fn basis(camera: &Camera) -> [V3; 3] {
    let back = (camera.eye - camera.target).unit_or(V3::Z);
    let side = camera.up.cross(back);
    let right = side.unit_or(if back.x.abs() < 0.9 { V3::X.cross(back).unit() } else { V3::Y.cross(back).unit() });
    [right, back.cross(right), back]
}
pub fn unproject(camera: &Camera, aspect: f32, at: [f32; 2], depth: f32) -> V3 {
    let [right, up, back] = basis(camera);
    let t = (camera.fov.to_radians() * 0.5).tan();
    let (x, y) = ((at[0] * 2. - 1.) * t * aspect, (1. - at[1] * 2.) * t);
    camera.eye + (right * x + up * y - back) * depth
}
pub fn project(camera: &Camera, aspect: f32, p: V3) -> Option<([f32; 2], f32)> {
    let [right, up, back] = basis(camera);
    let d = p - camera.eye;
    let depth = -d.dot(back);
    if depth <= 1e-3 {
        return None;
    }
    let t = (camera.fov.to_radians() * 0.5).tan() * depth;
    Some(([(d.dot(right) / (t * aspect) + 1.) * 0.5, (1. - d.dot(up) / t) * 0.5], depth))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::{Quat, Rigid, v3};
    fn map(w: u32, h: u32, f: impl Fn(f32, f32) -> (u32, u32)) -> IdMap {
        let ids: Vec<u32> = (0..w * h)
            .map(|i| {
                let (part, label) = f((i % w) as f32 + 0.5, (i / w) as f32 + 0.5);
                part | label << 16
            })
            .collect();
        let depth = ids.iter().map(|&i| if i == 0 { 0. } else { 300. + (i & 0xffff) as f32 }).collect();
        IdMap { width: w, height: h, ids, depth }
    }
    #[test]
    fn a_ring_is_anchored_in_its_band() {
        let ring = map(160, 100, |x, y| {
            let r = ((x - 80.).powi(2) + (y - 50.).powi(2)).sqrt();
            if (20. ..40.).contains(&r) { (7, 2) } else if r < 20. { (3, 1) } else { (0, 0) }
        });
        let spots = ring.spots(&[]);
        assert_eq!(spots.iter().map(|s| s.label).collect::<Vec<_>>(), [1, 2]);
        let (disc, band) = (spots[0], spots[1]);
        assert!((disc.anchor[0] - 0.5).abs() < 0.02 && (disc.anchor[1] - 0.5).abs() < 0.03, "{disc:?}");
        let r = ((band.anchor[0] * 160. - 80.).powi(2) + (band.anchor[1] * 100. - 50.).powi(2)).sqrt();
        assert!((27. ..33.).contains(&r), "{band:?}");
        assert_eq!((band.part, band.depth), (6, 307.));
        assert!((band.room * 100. - 10.).abs() < 1.5, "{band:?}");
        assert!((band.pixels as f32 - std::f32::consts::PI * 1200.).abs() < 40.);
        assert!((band.bounds[0] - 0.25).abs() < 0.01 && (band.bounds[2] - 0.75).abs() < 0.01);
    }
    #[test]
    fn a_label_split_by_another_part_uses_the_roomier_half() {
        let split = map(100, 60, |x, y| match (x, y) {
            (x, _) if !(5. ..95.).contains(&x) => (0, 0),
            (x, _) if (30. ..36.).contains(&x) => (2, 2),
            _ => (1, 1),
        });
        let s = split.spots(&[])[0];
        assert!(s.anchor[0] > 0.6 && s.anchor[0] < 0.7, "{s:?}");
    }
    #[test]
    fn an_anchor_stays_while_it_still_has_room() {
        let disc = |cx: f32| map(100, 100, move |x, y| if (x - cx).hypot(y - 50.) < 30. { (1, 1) } else { (0, 0) });
        let first = disc(50.).spots(&[]);
        assert_eq!(disc(55.).spots(&first)[0].anchor, first[0].anchor);
        assert_ne!(disc(75.).spots(&first)[0].anchor, first[0].anchor);
    }
    #[test]
    fn picking_finds_thin_structures_near_the_finger() {
        let line = map(100, 100, |x, _| if (40. ..41.).contains(&x) { (5, 0) } else { (0, 0) });
        assert_eq!(line.pick(0.405, 0.5, 0).unwrap().part, 4);
        assert_eq!(line.pick(0.43, 0.5, 0), None);
        assert_eq!(line.pick(0.43, 0.5, 4).unwrap().part, 4);
        assert_eq!(line.pick(1.2, 0.5, 2), None);
    }
    #[test]
    fn an_anchor_follows_its_joint() {
        let camera = Camera { eye: v3(100., 50., 400.), target: v3(5., 5., 0.), ..Default::default() };
        let (p, aspect) = (v3(12., -8., 20.), 1.6);
        let (at, depth) = project(&camera, aspect, p).unwrap();
        assert!((unproject(&camera, aspect, at, depth) - p).len() < 1e-2);
        let spot = Spot { label: 1, pixels: 9, share: 0., anchor: at, room: 0., bounds: [0.; 4], depth, part: 0 };
        let pose = |deg| [Affine::from(Rigid::about(v3(0., 10., 0.), Quat::axis_deg(V3::X, deg), V3::ZERO))];
        let anchor = Anchor::new(&spot, &camera, aspect, 0, &pose(20.));
        assert!((anchor.place(&camera, aspect, &pose(20.)).unwrap().0[0] - at[0]).abs() < 1e-4);
        let moved = pose(70.)[0].apply(pose(20.)[0].undo(p));
        let (want, got) = (project(&camera, aspect, moved).unwrap(), anchor.place(&camera, aspect, &pose(70.)).unwrap());
        assert!((want.0[0] - got.0[0]).abs() < 1e-4 && (want.0[1] - got.0[1]).abs() < 1e-4);
    }
}
