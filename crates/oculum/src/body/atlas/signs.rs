//! Labels that belong to the picture. Each hangs on a point of the surface, at an offset that is
//! chosen anew each time the view comes to rest, and moves with that point as one piece.
//!
//! Everything here is a pure function of its arguments. `annotations` keeps the state.
pub(super) type Point = [f32; 2];
/// Left, top, right, bottom.
pub(super) type Rect = [f32; 4];

/// From the point to the text, in points.
const REACH: [f32; 5] = [30., 44., 60., 74., 86.];
const RISE: [f32; 9] = [0., -8., 8., -15., 15., -22., 22., -36., 36.];
/// The line of a label is never longer.
#[cfg(test)]
pub(super) const LONGEST: f32 = 120.;
/// The piece at the text is horizontal and at least this long.
const LEVEL: f32 = 12.;
/// A line up to this many degrees from the horizontal counts as level.
pub(super) const LEVEL_SLOPE: f32 = 15.;
/// A label with a line this level stays where it is as long as its side is right.
const GOOD_SLOPE: f32 = 6.;
/// So close to the middle of the subject both sides are equally near: a label stays on its own.
const MIDDLE: f32 = 24.;
// With the wait before them (`board::SETTLE`), all changes after a turn take about 0.3 s.
const FADE_IN: f64 = 120.;
const FADE_OUT: f64 = 100.;
pub(super) const GLIDE: f64 = 200.;
/// A point that moves further than this at once has been replaced by another.
pub(super) const JUMP: f32 = 30.;

/// What a label needs to find its place.
#[derive(Clone, Copy, Debug)]
pub(super) struct Want {
    pub at: Point,
    /// Of the text.
    pub size: Point,
    /// The offset it has, if it was placed before.
    pub now: Option<Point>,
    /// It stays exactly there, on this page.
    pub hold: Option<usize>,
}
impl Want {
    /// The side of its point that is nearer to the edge of the subject: -1 left, 1 right.
    pub fn side(&self, middle: f32) -> f32 {
        match self.now {
            Some(now) if (self.at[0] - middle).abs() < MIDDLE => 1f32.copysign(now[0]),
            _ => if self.at[0] < middle { -1. } else { 1. },
        }
    }
    /// Its place is as good as a new one: on the nearer side, on a level line.
    pub fn good(&self, middle: f32) -> bool {
        self.now.is_some_and(|now| now[0] * self.side(middle) > 0. && slope(now) <= GOOD_SLOPE)
    }
}
/// The part of the stage that labels may use: `bounds` without `corner`, where a control is.
#[derive(Clone, Copy, Debug)]
pub(super) struct Room {
    pub bounds: Rect,
    pub corner: Rect,
}
impl Room {
    fn takes(&self, r: Rect) -> bool {
        let b = self.bounds;
        r[0] >= b[0] && r[1] >= b[1] && r[2] <= b[2] && r[3] <= b[3] && !overlap(r, self.corner)
    }
    /// 1 inside, 0 when `rect` lies more than a little outside or over the corner.
    pub fn edge(&self, [l, t, r, b]: Rect) -> f32 {
        let (o, c) = (self.bounds, self.corner);
        let out = (o[0] - l).max(o[1] - t).max(r - o[2]).max(b - o[3]);
        let over = (r - c[0]).min(c[2] - l).min(b - c[1]).min(c[3] - t);
        1. - (out.max(over).max(0.) / 16.).min(1.)
    }
}

/// Where the text of a label is.
pub(super) fn text_rect(at: Point, offset: Point, [w, h]: Point) -> Rect {
    let [x, y] = [at[0] + offset[0], at[1] + offset[1]];
    let left = if offset[0] < 0. { x - w } else { x };
    [left, y - h * 0.5, left + w, y + h * 0.5]
}
/// The line: from the point to the bend, and level from there to the text.
pub(super) fn line(at: Point, offset: Point) -> [Point; 3] {
    let end = [at[0] + offset[0], at[1] + offset[1]];
    let slanted = offset[1].abs().max((offset[0].abs() - LEVEL) * f32::from(offset[1] != 0.) * 0.6).min((offset[0].abs() - LEVEL).max(0.));
    [at, [at[0] + slanted.copysign(offset[0]), end[1]], end]
}
pub(super) fn length(offset: Point) -> f32 {
    let [a, b, c] = line([0.; 2], offset);
    (b[0] - a[0]).hypot(b[1] - a[1]) + (c[0] - b[0]).hypot(c[1] - b[1])
}
/// Degrees between the way from the point to the text and the horizontal.
pub(super) fn slope(offset: Point) -> f32 {
    offset[1].abs().atan2(offset[0].abs()).to_degrees()
}

fn cross(a: Point, b: Point, c: Point) -> f32 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}
fn intersects([a, b]: [Point; 2], [c, d]: [Point; 2]) -> bool {
    (0..2).all(|i| a[i].min(b[i]) <= c[i].max(d[i]) && c[i].min(d[i]) <= a[i].max(b[i]))
        && cross(a, b, c) * cross(a, b, d) <= 0.
        && cross(c, d, a) * cross(c, d, b) <= 0.
}
fn grown([l, t, r, b]: Rect, by: f32) -> Rect {
    [l - by, t - by, r + by, b + by]
}
fn within([x, y]: Point, [l, t, r, b]: Rect) -> bool {
    x >= l && x <= r && y >= t && y <= b
}
fn through(s: [Point; 2], r: Rect) -> bool {
    let [l, t, right, b] = r;
    within(s[0], r) || within(s[1], r) || [[l, t], [right, t], [right, b], [l, b], [l, t]].windows(2).any(|e| intersects(s, [e[0], e[1]]))
}
fn overlap(a: Rect, b: Rect) -> bool {
    a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3]
}
/// A label with its place.
#[derive(Clone, Copy, Debug)]
pub(super) struct Placed {
    pub at: Point,
    pub offset: Point,
    pub size: Point,
}
/// Two labels cannot be read side by side: text, lines or points cover each other.
pub(super) fn conflict(a: &Placed, b: &Placed) -> bool {
    let text = |p: &Placed| text_rect(p.at, p.offset, p.size);
    let (ra, rb) = (text(a), text(b));
    let parts = |p: &Placed| { let [x, y, z] = line(p.at, p.offset); [[x, y], [y, z]] };
    overlap(grown(ra, 3.), grown(rb, 3.))
        || parts(a).into_iter().any(|s| through(s, grown(rb, 2.)))
        || parts(b).into_iter().any(|s| through(s, grown(ra, 2.)))
        || parts(a).into_iter().any(|s| parts(b).into_iter().any(|t| intersects(s, t)))
        || (a.at[0] - b.at[0]).hypot(a.at[1] - b.at[1]) < 10.
}

/// Every place a label could have, the best first. `middle`: where the subject's middle is.
fn options(want: &Want, room: &Room, middle: f32) -> Vec<Point> {
    let near = want.side(middle);
    let mut all: Vec<(f32, Point)> = Vec::with_capacity(91);
    let mut offer = |offset: Point, bonus: f32| {
        let rect = text_rect(want.at, offset, want.size);
        // It does not cover the middle of the subject, whichever side it hangs on.
        let crosses = near * ((rect[0] + rect[2]) * 0.5 - middle) < 0.;
        if !room.takes(rect) || crosses {
            return;
        }
        // A longer level line is better than a slanted one, and that better than the far side.
        let steep = if slope(offset) > LEVEL_SLOPE { 90. } else if offset[1] != 0. { 50. } else { 0. };
        let far = if offset[0] * near < 0. { 110. } else { 0. };
        all.push((length(offset) + offset[1].abs() * 2. + steep + far - bonus, offset));
    };
    if let Some(now) = want.now {
        // A good place is kept. Any other counts like a new one, or nearly so.
        offer(now, if want.good(middle) { 1000. } else { 6. });
    }
    for side in [near, -near] {
        for x in REACH {
            for y in RISE {
                offer([x * side, y], 0.);
            }
        }
    }
    all.sort_by(|a, b| a.0.total_cmp(&b.0));
    all.into_iter().map(|o| o.1).collect()
}

/// Shares labels out over pages of at most `most`, the first of `wants` first. Each entry of a page
/// is an index and an offset. One that fits nowhere is left out.
pub(super) fn place(wants: &[Want], room: &Room, middle: f32, most: usize) -> Vec<Vec<(usize, Point)>> {
    let mut pages: Vec<Vec<(usize, Placed)>> = Vec::new();
    // What stays is there first; the others go round it.
    for (i, want) in wants.iter().enumerate() {
        if let (Some(page), Some(offset), true) = (want.hold, want.now, within(want.at, room.bounds)) {
            pages.resize_with(pages.len().max(page + 1), Vec::new);
            pages[page].push((i, Placed { at: want.at, offset, size: want.size }));
        }
    }
    for (i, want) in wants.iter().enumerate() {
        if want.hold.is_some() || !within(want.at, room.bounds) {
            continue;
        }
        let options = options(want, room, middle);
        let Some(&first) = options.first() else { continue };
        let placed = |offset| Placed { at: want.at, offset, size: want.size };
        // With hundreds of structures only the last pages still have room.
        let from = pages.len().saturating_sub(3);
        let found = pages.iter_mut().skip(from).filter(|p| p.len() < most).find_map(|page| {
            // Four of five lines are level: a page that would need more slanted ones is full.
            let slanted = page.iter().filter(|(_, p)| slope(p.offset) > LEVEL_SLOPE).count();
            let free = (slanted + 1) * 5 <= page.len() + 1;
            // With more labels than fit on one page, seven of ten lines are exactly horizontal.
            let bent = page.iter().filter(|(_, p)| p.offset[1] != 0.).count();
            let bend = wants.len() <= most || (bent + 1) * 10 <= (page.len() + 1) * 3;
            let &offset = options.iter().find(|&&o| (free || slope(o) <= LEVEL_SLOPE) && (bend || o[1] == 0.) && page.iter().all(|(_, other)| !conflict(&placed(o), other)))?;
            Some((page, offset))
        });
        match found {
            Some((page, offset)) => page.push((i, placed(offset))),
            None => pages.push(vec![(i, placed(first))]),
        }
    }
    pages.into_iter().filter(|p| !p.is_empty()).map(|p| p.into_iter().map(|(i, p)| (i, p.offset)).collect()).collect()
}

fn smooth(t: f64) -> f32 {
    let t = t.clamp(0., 1.) as f32;
    t * t * (3. - 2. * t)
}

/// Something that changes calmly from one value to another. Times in ms.
#[derive(Clone, Copy, Debug)]
pub(super) struct Fade {
    from: f32,
    to: f32,
    since: f64,
}
impl Fade {
    pub fn hidden() -> Self {
        Self { from: 0., to: 0., since: f64::MIN }
    }
    fn takes(&self) -> f64 {
        if self.to > self.from { FADE_IN } else { FADE_OUT }
    }
    pub fn at(&self, now: f64) -> f32 {
        self.from + (self.to - self.from) * smooth((now - self.since) / self.takes())
    }
    pub fn runs(&self, now: f64) -> bool {
        self.from != self.to && now - self.since < self.takes()
    }
    pub fn turn(&mut self, on: bool, now: f64) {
        let to = f32::from(on);
        if to != self.to {
            *self = Self { from: self.at(now), to, since: now };
        }
    }
}
/// The offset of a label on its way to a new place.
#[derive(Clone, Copy, Debug)]
pub(super) struct Glide {
    from: Point,
    pub to: Point,
    since: f64,
}
impl Glide {
    pub fn still(at: Point) -> Self {
        Self { from: at, to: at, since: f64::MIN }
    }
    pub fn at(&self, now: f64) -> Point {
        let k = smooth((now - self.since) / GLIDE);
        std::array::from_fn(|i| self.from[i] + (self.to[i] - self.from[i]) * k)
    }
    pub fn runs(&self, now: f64) -> bool {
        self.from != self.to && now - self.since < GLIDE
    }
    /// The way to a new place on the same side. `false`: it would pass over the point.
    pub fn turn(&mut self, to: Point, now: f64) -> bool {
        if to == self.to {
            return true;
        }
        let from = self.at(now);
        if from[0] * to[0] <= 0. {
            return false;
        }
        *self = Self { from, to, since: now };
        true
    }
}

/// Where the point of a label is drawn. It is on its place in the picture, except for a moment
/// after that place has been measured anew: the difference then goes away smoothly.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Slip {
    by: Point,
    since: f64,
}
impl Slip {
    const TIME: f64 = 90.;
    pub fn at(&self, now: f64) -> Point {
        let k = (-(now - self.since).max(0.) / Self::TIME).exp() as f32;
        self.by.map(|v| if v.abs() * k < 0.2 { 0. } else { v * k })
    }
    /// The place was `before` until now and is `after` from now on.
    pub fn add(&mut self, before: Point, after: Point, now: f64) {
        let left = self.at(now);
        *self = Self { by: std::array::from_fn(|i| before[i] - after[i] + left[i]), since: now };
    }
    pub fn runs(&self, now: f64) -> bool {
        self.at(now) != [0.; 2]
    }
}

/// Where points of a playing step have been, by time. The pictures of a loop are drawn once and
/// then shown again, and so are the places in them.
#[derive(Clone, Debug, Default)]
pub(super) struct Track {
    seen: Vec<(f32, Vec<(usize, [f32; 3])>)>,
}
impl Track {
    pub fn add(&mut self, t: f32, points: Vec<(usize, [f32; 3])>) {
        match self.seen.binary_search_by(|s| s.0.total_cmp(&t)) {
            Ok(i) => self.seen[i].1 = points,
            Err(i) => self.seen.insert(i, (t, points)),
        }
        if self.seen.len() > 600 {
            self.seen.remove(0);
        }
    }
    pub fn clear(&mut self) {
        self.seen.clear();
    }
    /// The point of `id` at `t`. `period`: the step repeats.
    pub fn at(&self, id: usize, t: f32, period: Option<f32>) -> Option<[f32; 3]> {
        let n = self.seen.len();
        if n == 0 {
            return None;
        }
        let t = period.map_or(t, |p| t.rem_euclid(p.max(1e-3)));
        let next = self.seen.partition_point(|s| s.0 < t);
        let get = |i: usize| (self.seen[i].0, self.seen[i].1.iter().find(|p| p.0 == id).map(|p| p.1));
        let before = if next > 0 { Some((get(next - 1), 0.)) } else { period.map(|p| (get(n - 1), -p)) };
        let after = if next < n { Some((get(next), 0.)) } else { period.map(|p| (get(0), p)) };
        let (Some(((ta, a), sa)), Some(((tb, b), sb))) = (before, after) else {
            return before.or(after).and_then(|((_, p), _)| p);
        };
        let (ta, tb) = (ta + sa, tb + sb);
        // Nothing is known of a longer gap: what was seen last counts, unless the picture of this
        // very moment is there. The first pictures of a step are drawn ahead of its time.
        if tb - ta > 0.7 {
            return if tb - t > 1e-3 && (t - ta < tb - t || period.is_none()) { a } else { b };
        }
        match (a, b) {
            (Some(a), Some(b)) => {
                let k = ((t - ta) / (tb - ta).max(1e-4)).clamp(0., 1.);
                Some(std::array::from_fn(|i| a[i] + (b[i] - a[i]) * k))
            }
            // It is covered in one of the two pictures: the nearer one decides.
            (a, b) => if t - ta < tb - t { a } else { b },
        }
    }
}

/// Width of a letter in the font of the labels, and height of a line.
const LETTER: f32 = 6.5;
pub(super) const LINE: f32 = 13.5;

/// A name in up to three lines of about equal length, broken between words.
pub(super) fn lines(name: &str, widest: f32) -> Vec<String> {
    let count = |s: &str| s.chars().count();
    let fits = ((widest - 10.) / LETTER) as usize;
    let words: Vec<&str> = name.split_whitespace().collect();
    // As few lines as possible, each as short as that allows.
    let split = |limit: usize| {
        let mut out: Vec<String> = Vec::new();
        for word in &words {
            match out.last_mut() {
                Some(line) if count(line) + 1 + count(word) <= limit => {
                    line.push(' ');
                    line.push_str(word);
                }
                _ => out.push((*word).to_owned()),
            }
        }
        out
    };
    let least = split(fits).len();
    let mut best = split(fits);
    for limit in (1..fits).rev() {
        let next = split(limit);
        if next.len() > least {
            break;
        }
        best = next;
    }
    if best.len() > 3 {
        best.truncate(3);
        best[2].push('…');
    }
    best
}
pub(super) fn text_size(lines: &[String]) -> Point {
    let longest = lines.iter().map(|l| l.chars().count()).max().unwrap_or(1) as f32;
    [longest * LETTER + 10., LINE * lines.len() as f32 + 6.]
}

#[cfg(test)]
#[path = "signs_tests.rs"]
mod tests;
