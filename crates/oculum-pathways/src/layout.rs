//! Places for the parts and labels of one map in a given window, without overlaps.

use crate::network::{Kind, Layer, Network, Part};

/// Height of a map in its own units; the width is 100.
pub const HEIGHT: f32 = 140.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub fn overlaps(&self, o: &Self) -> bool {
        self.x < o.x + o.w && o.x < self.x + self.w && self.y < o.y + o.h && o.y < self.y + self.h
    }

    /// Length of the piece of a line that runs inside.
    fn crossed(&self, a: (f32, f32), b: (f32, f32)) -> f32 {
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let (mut from, mut to) = (0.0f32, 1.0f32);
        for (p, d, low, high) in [(a.0, dx, self.x, self.x + self.w), (a.1, dy, self.y, self.y + self.h)] {
            if d.abs() < 1e-6 {
                if p < low || p > high {
                    return 0.0;
                }
            } else {
                let (t0, t1) = ((low - p) / d, (high - p) / d);
                from = from.max(t0.min(t1));
                to = to.min(t0.max(t1));
            }
        }
        (to - from).max(0.0) * dx.hypot(dy)
    }
}

/// Which half of a map is shown. The map of the eye's arteries is too full for a phone: one eye at a time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    Whole,
    /// The left half of the map: the left side of the person.
    LeftHalf,
    RightHalf,
}

#[derive(Clone, Copy, Debug)]
pub struct Window {
    pub width: f32,
    pub height: f32,
    /// Size of the letters in pixels.
    pub letters: f32,
    pub view: View,
}

impl Window {
    pub const DESKTOP: Self = Self { width: 640.0, height: 760.0, letters: 13.0, view: View::Whole };
    pub const PHONE: Self = Self { width: 360.0, height: 560.0, letters: 11.0, view: View::Whole };

    pub const fn half(self, view: View) -> Self {
        Self { view, ..self }
    }
}

#[derive(Clone, Debug)]
pub struct Placed {
    pub key: &'static str,
    pub at: (f32, f32),
    /// Radius of the point. Muscle and retina are cells that carry their short name inside.
    pub radius: f32,
    pub label: Rect,
}

impl Placed {
    pub fn point(&self) -> Rect {
        Rect { x: self.at.0 - self.radius, y: self.at.1 - self.radius, w: 2.0 * self.radius, h: 2.0 * self.radius }
    }
}

#[derive(Clone, Debug)]
pub struct Map {
    pub placed: Vec<Placed>,
    /// Lines between parts that are both on the map.
    pub lines: Vec<(&'static str, &'static str)>,
}

/// Places of parts of another map that this one starts from.
const GUESTS: [(Layer, &str, (f32, f32)); 4] = [
    (Layer::Pupil, "nerve-l", (30.0, 6.0)),
    (Layer::Pupil, "nerve-r", (70.0, 6.0)),
    (Layer::Pupil, "tract-l", (30.0, 26.0)),
    (Layer::Pupil, "tract-r", (70.0, 26.0)),
];

/// Width of a text: a safe mean for letters of a sans-serif face. The interface can measure instead.
pub fn text_width(text: &str, letters: f32) -> f32 {
    text.chars().count() as f32 * letters * 0.56
}

/// Cells of the plates carry their number or letters inside.
pub fn is_cell(part: &Part) -> bool {
    part.kind == Kind::Muscle || (part.kind == Kind::Retina && part.key.starts_with("inner"))
}

pub fn map(network: &Network, layer: Layer, window: Window) -> Map {
    let half = |x: f32| match window.view {
        View::Whole => (0.0..=100.0).contains(&x).then_some(x),
        View::LeftHalf => (x <= 50.0).then_some(x * 2.0),
        View::RightHalf => (x >= 50.0).then_some((x - 50.0) * 2.0),
    };
    // Room for labels at the edges.
    let (side, top) = (window.letters * 2.2, window.letters * 1.6);
    let place = |at: (f32, f32)| {
        half(at.0).map(|x| (side + x / 100.0 * (window.width - 2.0 * side), top + at.1 / HEIGHT * (window.height - 2.0 * top)))
    };
    let shown: Vec<(&Part, (f32, f32))> = network
        .parts
        .iter()
        .filter_map(|p| {
            let at = if p.layer == layer { p.at } else { GUESTS.iter().find(|g| g.0 == layer && g.1 == p.key)?.2 };
            Some((p, place(at)?))
        })
        .collect();
    let find = |key: &str| shown.iter().find(|s| s.0.key == key).map(|s| s.1);
    let mut lines: Vec<(&'static str, &'static str)> = Vec::new();
    for l in &network.links {
        // The plates show their supply by colour, not by lines. A bypass is drawn only when it is used.
        let cell = network.part(l.to).is_some_and(is_cell) || network.part(l.from).is_some_and(is_cell);
        if !cell && find(l.from).is_some() && find(l.to).is_some() && !lines.contains(&(l.from, l.to)) {
            lines.push((l.from, l.to));
        }
    }
    let (r, line) = (window.letters * 0.42, window.letters * 1.25);
    let mut placed: Vec<Placed> = Vec::new();
    for (p, at) in shown.iter().filter(|s| is_cell(s.0)) {
        let (w, radius) = (text_width(p.short, window.letters), window.letters * 0.8);
        placed.push(Placed { key: p.key, at: *at, radius, label: Rect { x: at.0 - w / 2.0, y: at.1 - line / 2.0, w, h: line } });
    }
    let points: Vec<Rect> = shown
        .iter()
        .map(|s| {
            let r = if is_cell(s.0) { window.letters * 0.8 } else { r };
            Rect { x: s.1.0 - r, y: s.1.1 - r, w: 2.0 * r, h: 2.0 * r }
        })
        .collect();
    // The fullest places first: they have the fewest choices.
    let crowd = |at: (f32, f32)| shown.iter().filter(|s| (s.1.0 - at.0).abs() < 90.0 && (s.1.1 - at.1).abs() < 40.0).count();
    let mut order: Vec<_> = shown.iter().filter(|s| !is_cell(s.0)).collect();
    order.sort_by_key(|s| std::cmp::Reverse(crowd(s.1)));
    for (p, at) in order {
        let w = text_width(p.short, window.letters);
        let mut best: Option<(f32, Rect)> = None;
        for ring in 0..5 {
            let gap = r + 3.0 + ring as f32 * window.letters * 0.5;
            for turn in 0..16 {
                let a = turn as f32 * std::f32::consts::TAU / 16.0;
                let (dx, dy) = (a.cos(), a.sin());
                // The nearest edge of the label touches the ring.
                let (cx, cy) = (at.0 + dx * (gap + w / 2.0), at.1 + dy * (gap + line / 2.0));
                let rect = Rect { x: cx - w / 2.0, y: cy - line / 2.0, w, h: line };
                let inside = rect.x >= 1.0 && rect.y >= 1.0 && rect.x + w <= window.width - 1.0 && rect.y + line <= window.height - 1.0;
                let free = !points.iter().any(|q| q.overlaps(&rect)) && !placed.iter().any(|q| q.label.overlaps(&rect));
                if !inside || !free {
                    continue;
                }
                let crossed: f32 = lines.iter().filter_map(|l| Some(rect.crossed(find(l.0)?, find(l.1)?))).sum();
                let cost = crossed + ring as f32 * 6.0 + dy.abs() * 3.0;
                if best.is_none_or(|b| cost < b.0) {
                    best = Some((cost, rect));
                }
            }
        }
        // Without a free place the label lies on the point; the test finds it.
        let label = best.map_or(Rect { x: at.0 - w / 2.0, y: at.1 - line / 2.0, w, h: line }, |b| b.1);
        placed.push(Placed { key: p.key, at: *at, radius: r, label });
    }
    Map { placed, lines }
}
