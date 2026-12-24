//! The labels of a view from frame to frame: which there are, where each hangs, and how it comes,
//! goes and changes its place. It knows nothing of the interface or the renderers.
use super::signs::{self, Fade, Glide, Point, Rect, Slip, Want};

/// The view has come to rest after this long: longer than between two notches of a wheel.
pub(super) const SETTLE: f64 = 100.;
/// The same with the button or the finger still down.
pub(super) const HOLD: f64 = 250.;
/// Labels are placed anew after a movement that has taken one of them further than this (points).
/// Less is the tremble of a hand.
const MOVED: f32 = 3.;
/// Between two frames while something fades or glides, and while the tissue moves.
pub(super) const FRAME: f64 = 16.;
const PLAYING: f64 = 33.;

/// A structure that can be seen now.
#[derive(Clone, Copy, Debug)]
pub(super) struct Found {
    pub id: usize,
    pub point: [f32; 3],
    /// Smaller is more important.
    pub rank: u32,
}
struct Sign {
    id: usize,
    name: String,
    lines: Vec<String>,
    size: Point,
    rank: u32,
    point: [f32; 3],
    /// Where the point was on the stage when places were last given.
    at: Point,
    /// The same for the last movement. Both go with the tissue, so only the camera counts.
    mark: Point,
    offset: Glide,
    page: usize,
    fade: Fade,
    slip: Slip,
    /// How far the tissue moved it with the last frame.
    pace: Point,
    /// Where it appears again once it has faded out.
    next: Option<([f32; 3], Point)>,
    /// It has no place any more and goes once it has faded out.
    leaves: bool,
}
/// A label as it is drawn in this frame.
#[derive(Clone, Debug)]
pub(super) struct Drawn {
    pub id: usize,
    #[cfg(test)]
    pub name: String,
    pub line: [Point; 3],
    pub rect: Rect,
    pub alpha: f32,
}
/// A name on the open page, whether it can be seen now or not.
pub(super) struct Name<'a> {
    pub id: usize,
    pub name: &'a str,
    pub lines: &'a [String],
    pub size: Point,
    /// It hangs on the left of its point.
    pub left: bool,
}
pub(super) struct View<'a> {
    /// Of everything that decides which labels belong here. Another key starts afresh.
    pub key: u64,
    /// Of the camera.
    pub pose: u64,
    /// Grows with every look at what is visible.
    pub news: u64,
    /// Neither turned nor zoomed by the reader.
    pub resting: bool,
    /// The button or a finger is down, and nothing else moves the camera.
    pub held: bool,
    /// The tissue moves by itself.
    pub playing: bool,
    pub calm: bool,
    /// The part of the stage that labels may use.
    pub bounds: Rect,
    /// Labels on a page, and how wide a name can be.
    pub most: usize,
    pub widest: f32,
    pub page: usize,
    pub found: &'a [Found],
    pub name: &'a dyn Fn(usize) -> String,
    /// The place of a point on the stage.
    pub place: &'a dyn Fn(usize, [f32; 3]) -> Option<Point>,
}
#[derive(Default)]
pub(super) struct Board {
    key: u64,
    signs: Vec<Sign>,
    /// Pages of labels.
    pub count: usize,
    pose: u64,
    /// When the view last moved.
    moved: f64,
    news: u64,
    /// There is something to do when the view rests: new structures, or, if `turned`, new places.
    dirty: bool,
    turned: bool,
    playing: bool,
    /// The tissue has just stopped.
    stopped: bool,
}
impl Board {
    /// Brings the labels up to `now` and says what to draw, and when to come again.
    pub fn frame(&mut self, view: &View, now: f64) -> (Vec<Drawn>, Option<f64>) {
        let fresh = self.key != view.key || self.pose == 0;
        if fresh {
            *self = Board { key: view.key, pose: view.pose.max(1), moved: f64::MIN, ..Default::default() };
        }
        if self.pose != view.pose.max(1) {
            (self.pose, self.dirty, self.turned) = (view.pose.max(1), true, true);
            // A hand that holds still trembles.
            if !view.held || self.signs.iter().all(|s| s.leaves) || self.away(view, |s| s.mark) {
                self.moved = now;
                for s in &mut self.signs {
                    s.mark = (view.place)(s.id, s.point).unwrap_or(s.mark);
                }
            }
        }
        // A step that stops is the end of a movement too.
        if std::mem::replace(&mut self.playing, view.playing) && !view.playing {
            (self.moved, self.dirty, self.stopped) = (now, true, true);
        }
        let news = self.news != view.news;
        self.news = view.news;
        // While the tissue moves, labels stay as they are; only new structures get one.
        let known = |id: usize| self.signs.iter().any(|s| s.id == id && !s.leaves);
        self.dirty |= news && (!view.playing || view.found.iter().any(|f| !known(f.id)));
        self.follow(view, now);
        let wait = if view.resting { Some(SETTLE) } else { view.held.then_some(HOLD) };
        let settled = wait.is_some_and(|wait| now - self.moved >= wait);
        if (fresh || self.dirty && settled) && !view.found.is_empty() {
            // Places are given once after a movement. What the renderer finds later is added to them.
            // A release after a rest finds everything in its place.
            let anew = fresh || self.stopped || self.turned && self.away(view, |s| s.at);
            self.arrange(view, anew, now);
            (self.dirty, self.turned, self.stopped) = (false, false, false);
        }
        self.signs.retain(|s| !s.leaves || s.fade.runs(now));
        let page = view.page % self.count.max(1);
        // Nothing fades or glides for a reader who wants no motion.
        let at = if view.calm { f64::MAX } else { now };
        let mut drawn = Vec::new();
        let mut runs = false;
        for s in self.signs.iter().filter(|s| s.page == page) {
            runs |= !view.calm && (s.fade.runs(now) || s.offset.runs(now) || s.slip.runs(now));
            let alpha = s.fade.at(at);
            if alpha <= 0.004 {
                continue;
            }
            let Some(p) = (view.place)(s.id, s.point) else { continue };
            let slip = s.slip.at(at);
            let (p, offset) = ([p[0] + slip[0], p[1] + slip[1]], s.offset.at(at));
            let rect = signs::text_rect(p, offset, s.size);
            let alpha = alpha * signs::edge(rect, view.bounds);
            if alpha > 0.004 {
                drawn.push(Drawn {
                    id: s.id,
                    #[cfg(test)]
                    name: s.name.clone(),
                    line: signs::line(p, offset),
                    rect,
                    alpha,
                });
            }
        }
        let again = if runs {
            Some(FRAME)
        } else if let (true, Some(wait)) = (self.dirty, wait) {
            Some((self.moved + wait - now).max(FRAME))
        } else {
            (view.playing && !drawn.is_empty()).then_some(PLAYING)
        };
        (drawn, again)
    }

    /// The names of a page. They change only when places are given.
    pub fn names(&self, page: usize) -> impl Iterator<Item = Name<'_>> {
        let page = page % self.count.max(1);
        self.signs.iter().filter(move |s| s.page == page).map(|s| Name { id: s.id, name: &s.name, lines: &s.lines, size: s.size, left: s.offset.to[0] < 0. })
    }

    /// Whether the camera has taken a label further from `mark` than a hand trembles.
    fn away(&self, view: &View, mark: impl Fn(&Sign) -> Point) -> bool {
        self.signs.iter().filter(|s| !s.leaves && s.next.is_none()).any(|s| {
            let m = mark(s);
            (view.place)(s.id, s.point).is_some_and(|p| (p[0] - m[0]).hypot(p[1] - m[1]) > MOVED)
        })
    }

    /// Every label goes with its point. One whose point cannot be seen fades out.
    fn follow(&mut self, view: &View, now: f64) {
        for s in &mut self.signs {
            let found = view.found.iter().find(|f| f.id == s.id).filter(|_| !s.leaves);
            if let Some(f) = found.filter(|f| f.point != s.point && s.next.is_none()) {
                match ((view.place)(s.id, s.point), (view.place)(f.id, f.point)) {
                    // The renderer has chosen another point: appear there anew.
                    (Some(a), Some(b)) if (a[0] - b[0]).hypot(a[1] - b[1]) > signs::JUMP => s.next = Some((f.point, s.offset.to)),
                    (Some(a), Some(b)) => {
                        // Moving tissue goes on as before. Anything else is a correction.
                        let step = [b[0] - a[0], b[1] - a[1]];
                        let extra = (step[0] - s.pace[0]).hypot(step[1] - s.pace[1]);
                        if extra > if view.playing { 7. } else { 1.5 } {
                            s.slip.add([a[0] + s.pace[0], a[1] + s.pace[1]], b, now);
                        } else {
                            s.pace = if view.playing { step } else { [0.; 2] };
                        }
                        for m in [&mut s.at, &mut s.mark] {
                            *m = [m[0] + step[0], m[1] + step[1]];
                        }
                        s.point = f.point;
                    }
                    _ => s.point = f.point,
                }
            }
            if s.next.is_some() && (view.calm || s.fade.at(now) <= 0.) {
                let (point, offset) = s.next.take().unwrap();
                (s.point, s.offset, s.slip) = (found.map_or(point, |f| f.point), Glide::still(offset), Slip::default());
                if let Some(p) = (view.place)(s.id, s.point) {
                    (s.at, s.mark) = (p, p);
                }
            }
            s.fade.turn(found.is_some() && s.next.is_none(), now);
        }
    }

    /// Finds a place for everything that is visible. `anew`: on the nearer free side and level with
    /// its point, after a movement. A label whose place is still good keeps it; the others glide
    /// on the same side, and fade over to the other. Otherwise only new structures get a place.
    fn arrange(&mut self, view: &View, anew: bool, now: f64) {
        let old = |id: usize| self.signs.iter().find(|s| s.id == id && !s.leaves);
        let mut entries: Vec<(Found, Point)> = view.found.iter().filter_map(|f| Some((*f, (view.place)(f.id, f.point)?))).collect();
        let [low, high] = entries.iter().fold([f32::MAX, f32::MIN], |[l, h], (_, at)| [l.min(at[0]), h.max(at[0])]);
        let middle = (low + high) * 0.5;
        let want = |f: &Found, at: Point, size: Point| {
            // One that appears on another point of its structure is placed like a new one.
            let known = old(f.id).filter(|s| s.next.is_none_or(|n| n.0 == s.point));
            Want {
                at,
                size,
                now: known.map(|s| s.next.map_or(s.offset.to, |n| n.1)),
                hold: known.filter(|_| !anew).map(|s| s.page),
            }
        };
        // Who is on a page stays on it, and what does not have to move comes first.
        entries.sort_by_key(|(f, at)| (old(f.id).map_or(usize::MAX, |s| s.page), !want(f, *at, [0.; 2]).good(middle), f.rank, f.id));
        let names: Vec<(String, Vec<String>, Point)> = entries
            .iter()
            .map(|(f, _)| match old(f.id) {
                Some(s) => (s.name.clone(), s.lines.clone(), s.size),
                None => {
                    let name = (view.name)(f.id);
                    let lines = signs::lines(&name, view.widest);
                    let size = signs::text_size(&lines);
                    (name, lines, size)
                }
            })
            .collect();
        let wants: Vec<Want> = entries.iter().zip(&names).map(|((f, at), (_, _, size))| want(f, *at, *size)).collect();
        let pages = signs::place(&wants, view.bounds, middle, view.most);
        self.count = pages.len();
        let mut stays = vec![false; self.signs.len()];
        let mut new = Vec::new();
        for (page, labels) in pages.into_iter().enumerate() {
            for (i, offset) in labels {
                let (f, at) = entries[i];
                match self.signs.iter().position(|s| s.id == f.id && !s.leaves) {
                    Some(k) => {
                        stays[k] = true;
                        let s = &mut self.signs[k];
                        s.page = page;
                        if anew {
                            (s.at, s.mark) = (at, at);
                        }
                        if let Some(next) = &mut s.next {
                            next.1 = offset;
                        } else if !s.offset.turn(offset, now) {
                            s.next = Some((s.point, offset));
                            s.fade.turn(false, now);
                        }
                    }
                    None => {
                        let mut fade = Fade::hidden();
                        fade.turn(true, now);
                        let (name, lines, size) = names[i].clone();
                        new.push(Sign { id: f.id, name, lines, size, rank: f.rank, point: f.point, at, mark: at, offset: Glide::still(offset), page, fade, slip: Slip::default(), pace: [0.; 2], next: None, leaves: false });
                    }
                }
            }
        }
        for (s, stays) in self.signs.iter_mut().zip(stays) {
            if !stays {
                s.leaves = true;
                s.fade.turn(false, now);
            }
        }
        self.signs.extend(new);
        self.signs.sort_by_key(|s| (s.page, s.rank));
    }
}

#[cfg(test)]
#[path = "board_tests.rs"]
mod tests;
