use crate::{
    End, Knot, Tree,
    curve::{Piece, Place},
    joint::side,
    vector::*,
};

/// What the tubes are made for.
#[derive(Clone, Copy, Debug)]
pub struct View {
    /// Pixels that the outline may be off.
    pub error: f32,
    /// A cut shows walls and lumen.
    pub open: bool,
}

/// Thickness of a vessel's wall.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Wall {
    Artery,
    Vein,
    /// Nerves and other solid cords.
    Solid,
}
impl Wall {
    /// Metres, for an outer radius. Through the values for aorta, artery, vena cava and vein in
    /// Burton, Physiol. Rev. 1954;34:619 (2 mm at 25 mm of lumen, 1 at 4; 1.5 at 30, 0.5 at 5).
    pub fn of(self, radius: f32) -> f32 {
        let [near, far] = match self {
            Self::Artery => [[0.003, 0.001], [0.014_5, 0.002]],
            Self::Vein => [[0.003, 0.000_5], [0.016_5, 0.001_5]],
            Self::Solid => return radius,
        };
        if radius < near[0] {
            return radius * near[1] / near[0];
        }
        near[1] + (far[1] - near[1]) * ((radius - near[0]) / (far[0] - near[0])).min(1.)
    }
}

#[derive(Clone, Debug, Default)]
pub struct Mesh {
    pub pos: Vec<V3>,
    pub normal: Vec<V3>,
    pub tris: Vec<[u32; 3]>,
    /// Part, and the end of its triangles.
    pub parts: Vec<(u32, u32)>,
}

/// Sides of a ring, and how much wider its corners stand so that it is as much too wide at the
/// corners as it is too narrow between them.
fn sides(radius: f32, error: f32) -> (usize, f32) {
    let q = error / radius.max(1e-9);
    let n = if q >= 1. / 3. { 3. } else { (std::f32::consts::PI / ((1. - q) / (1. + q)).acos()).ceil().min(96.) };
    (n as usize, 2. / (1. + (std::f32::consts::PI / n).cos()))
}

struct Mouth<'a> {
    /// The vessel, around the mouth.
    rough: &'a [Place],
    /// The end of the line, and how far from it the vessel is looked at.
    end: V3,
    reach: f32,
    /// Reach of the soft edge.
    soft: f32,
    last: bool,
}

/// Places along a piece, close enough for the bend and for the edge at a mouth.
fn walk(piece: &Piece, from: (f32, Place), to: (f32, Place), depth: u8, error: f32, mouths: &[Mouth], out: &mut Vec<Place>) {
    let (a, b) = (from.1, to.1);
    let t = (from.0 + to.0) * 0.5;
    let middle = piece.place(t);
    let long = dist(a.at, b.at);
    let turn = dot(a.along, b.along).clamp(-1., 1.).acos();
    let r = a.radius.max(b.radius);
    let split = depth < 9 && {
        let bend = (long + r * turn) * turn / 8. > error;
        // Light shows a bend that the outline does not.
        let facets = turn > 0.45 && r > error * 6.;
        let swell = (middle.radius - 0.5 * (a.radius + b.radius)).abs() > error || dist(middle.at, lerp(a.at, b.at, 0.5)) > error;
        let edge = mouths.iter().any(|m| {
            m.soft > error * 4. && long > m.soft * 0.3 && dist(middle.at, m.end) - long < m.reach && {
                let d = side(m.rough, middle.at).0;
                d - 0.5 * long < r + m.soft && d + 0.5 * long > -r
            }
        });
        bend || facets || swell || edge
    };
    if split {
        walk(piece, from, (t, middle), depth + 1, error, mouths, out);
        walk(piece, (t, middle), to, depth + 1, error, mouths, out);
    } else {
        out.push(b);
    }
}

/// The tubes of all lines whose part is shown, in the order of the lines. `scale`: pixels for a
/// metre in a box, so that what lies outside the picture can stay coarse.
pub fn make(tree: &Tree, view: View, scale: impl Fn([V3; 2]) -> f32, shown: impl Fn(u32) -> bool, wall: impl Fn(u32) -> Wall) -> Mesh {
    let mut out = Mesh::default();
    for (i, line) in tree.lines.iter().enumerate() {
        if !shown(line.part) {
            continue;
        }
        let widest = line.knots.iter().map(|k| k.radius).fold(0., f32::max);
        let pieces = line.pieces();
        if widest <= 0. || pieces.is_empty() {
            continue;
        }
        // Without its vessel a branch has an end of its own.
        let ends = tree.ends[i].map(|e| match e {
            End::Branch(j) | End::Follows(j) | End::Short(j, _) if !shown(tree.lines[j as usize].part) => End::Free,
            e => e,
        });
        let mouths: Vec<Mouth> = (0..2)
            .filter_map(|k| {
                let End::Branch(j) = ends[k] else { return None };
                let rough = &tree.rough[j as usize][..];
                let Knot { at: end, radius: own } = line.knots[if k == 0 { 0 } else { line.knots.len() - 1 }];
                let near = (0..rough.len()).min_by(|&a, &b| (dist(rough[a].at, end) - rough[a].radius).total_cmp(&(dist(rough[b].at, end) - rough[b].radius)))?;
                let theirs = rough[near].radius;
                let reach = 4. * (own + theirs);
                // Until it is out of reach on both sides.
                let far = |i: &usize| dist(rough[*i].at, end) > reach + theirs;
                let from = (0..near).rev().find(far).unwrap_or(0);
                let to = (near + 1..rough.len()).find(far).unwrap_or(rough.len() - 1);
                Some(Mouth { rough: &rough[from..=to], end, reach, soft: 0.6 * own.min(theirs), last: k == 1 })
            })
            .collect();
        let first = pieces[0].place(0.);
        let mut places = vec![first];
        let mut from = first;
        let mut error = f32::INFINITY;
        for p in &pieces {
            let to = p.place(1.);
            let own = view.error / scale(p.bounds()).max(1e-3);
            error = error.min(own);
            walk(p, (0., from), (1., to), 0, own, &mouths, &mut places);
            from = to;
        }
        let shell = Shell { places: &places, ends, mouths: &mouths, error, open: view.open };
        shell.add(sides(widest, error), None, &mut out);
        let wall = wall(line.part);
        if view.open && wall != Wall::Solid {
            shell.add(sides(widest, error), Some(wall), &mut out);
        }
        let end = out.tris.len() as u32;
        match out.parts.last_mut() {
            Some(last) if last.0 == line.part => last.1 = end,
            _ => out.parts.push((line.part, end)),
        }
    }
    out
}

struct Shell<'a> {
    places: &'a [Place],
    ends: [End; 2],
    mouths: &'a [Mouth<'a>],
    error: f32,
    open: bool,
}
impl Shell<'_> {
    /// The outside, or with `inside` the lumen, which faces the other way.
    fn add(&self, (n, wide): (usize, f32), inside: Option<Wall>, out: &mut Mesh) {
        let base = out.pos.len() as u32;
        let places = self.places;
        let size = |p: &Place| (p.radius - inside.map_or(0., |w| w.of(p.radius))).max(0.);
        // Carries the frame along without twist.
        let mut frame = across(places[0].along);
        let last = places.len() - 1;
        // Rings: place, shift along the line, radius, lean of the normal along the line.
        let mut rings: Vec<(usize, f32, f32, f32)> = vec![];
        // A lumen goes on into the next one.
        let capped = |end: End| match end {
            End::Free | End::Short(..) => true,
            End::Follows(_) => !self.open,
            End::Branch(_) => inside.is_none(),
        };
        let caps = self.ends.map(capped);
        let steps = |k: usize| if matches!(self.ends[k], End::Free | End::Short(..)) { (n / 6).max(1) } else { 1 };
        let quarter = |i: usize, m: usize| (i as f32 / m as f32 * std::f32::consts::FRAC_PI_2).sin_cos();
        if caps[0] {
            let (r, m) = (size(&places[0]), steps(0));
            rings.extend((1..m).rev().map(|i| quarter(i, m)).map(|(s, c)| (0, -r * s, r * c, -s)));
        }
        for (i, p) in places.iter().enumerate() {
            let (a, b) = (&places[i.saturating_sub(1)], &places[(i + 1).min(last)]);
            let rise = (size(b) - size(a)) / dist(a.at, b.at).max(1e-9);
            rings.push((i, 0., size(p), (-rise / (1. + rise * rise).sqrt()).clamp(-0.9, 0.9)));
        }
        if caps[1] {
            let (r, m) = (size(&places[last]), steps(1));
            rings.extend((1..m).map(|i| quarter(i, m)).map(|(s, c)| (last, r * s, r * c, s)));
        }
        let turn: Vec<(f32, f32)> = (0..n).map(|s| (s as f32 / n as f32 * std::f32::consts::TAU).sin_cos()).collect();
        let sign = if inside.is_some() { -1. } else { 1. };
        // Inside of the vessel that the line comes from.
        let mut hidden: Vec<bool> = vec![];
        let mut now = 0;
        for &(i, shift, r, lean) in &rings {
            let p = &places[i];
            if i != now {
                let next = unit(mad(frame, p.along, -dot(frame, p.along)));
                frame = if next == [0.; 3] { across(p.along) } else { next };
                now = i;
            }
            let other = cross(p.along, frame);
            let centre = mad(p.at, p.along, shift);
            for &(s, c) in &turn {
                let o = add(mul(frame, c), mul(other, s));
                let mut at = mad(centre, o, r * wide);
                let mut normal = unit(mad(mul(o, (1. - lean * lean).sqrt()), p.along, lean));
                let mut buried = false;
                for m in self.mouths {
                    // Only the half of the line at this mouth.
                    if (i * 2 > last) != m.last && last > 2 || dist(p.at, m.end) > m.reach {
                        continue;
                    }
                    let (d, way) = side(m.rough, at);
                    buried |= d < if inside.is_some() { -m.soft * 0.8 - self.error } else { -self.error };
                    if inside.is_none() && d < m.soft {
                        let w = (1. - d / m.soft).clamp(0., 1.);
                        let c = (1. - w * w).max(0.).sqrt();
                        at = mad(at, o, m.soft * (1. - c));
                        let (now, away) = side(m.rough, at);
                        at = mad(at, away, d.max(-r) - now);
                        normal = unit(mad(mul(normal, c), way, w));
                    }
                }
                hidden.push(buried);
                out.pos.push(at);
                out.normal.push(mul(normal, sign));
            }
        }
        let mut tri = |t: [u32; 3], hidden: &[bool]| {
            if t.iter().all(|&v| hidden[v as usize]) {
                return;
            }
            let [a, b, c] = t.map(|v| v + base);
            out.tris.push(if inside.is_some() { [a, c, b] } else { [a, b, c] });
        };
        let id = |ring: usize, s: usize| (ring * n + s % n) as u32;
        for ring in 0..rings.len() - 1 {
            for s in 0..n {
                let (a, b, c, d) = (id(ring, s), id(ring, s + 1), id(ring + 1, s + 1), id(ring + 1, s));
                tri([a, b, c], &hidden);
                tri([a, c, d], &hidden);
            }
        }
        // Flat to the tip: rings of the round end stop one step before it.
        let mut tips = vec![];
        for (k, (ring, place)) in [(0, &places[0]), (rings.len() - 1, &places[last])].into_iter().enumerate() {
            if !caps[k] {
                continue;
            }
            let tip = (rings.len() * n + tips.len()) as u32;
            // The tip lies as deep as the ring around it.
            hidden.push((0..n).all(|s| hidden[ring * n + s]));
            let way = if k == 0 { -1. } else { 1. };
            for s in 0..n {
                let (a, b) = (id(ring, s), id(ring, s + 1));
                tri(if k == 0 { [tip, b, a] } else { [tip, a, b] }, &hidden);
            }
            let round = matches!(self.ends[k], End::Free | End::Short(..));
            tips.push((mad(place.at, place.along, way * if round { size(place) } else { 0. }), mul(place.along, way * sign)));
        }
        for (at, normal) in tips {
            out.pos.push(at);
            out.normal.push(normal);
        }
    }
}
