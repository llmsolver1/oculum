//! What a reader sees while something moves: is every picture the right one for its time?
//!
//!     cargo test -p oculum-stage --test even -- --nocapture
//!
//! A laptop with its own GPU showed torn edges in every turn and small jumps in every motion: pictures
//! were moved to another camera, blended with their neighbours, and drawn for other moments than those
//! they were shown at. Here each display frame is compared with the picture that belongs there.
use oculum_stage::{
    phases::Cycle,
    plan::{Clock, Draw, Next, Planner, View},
};

const FRAME: f64 = 1_000. / 60.;
const FULL: f32 = 2_000_000.;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Picture {
    /// Where the camera was, in degrees or in steps of a zoom.
    camera: f64,
    t: f64,
    pixels: f32,
}
/// One display frame.
struct Seen {
    at: f64,
    camera: f64,
    picture: Picture,
    /// It had to be moved to the camera of now, or is blended with another.
    moved: bool,
    blended: bool,
}
struct Sim {
    planner: Planner<Picture>,
    /// ms that do not depend on the size, and for all pixels of the stage.
    gpu: [f32; 2],
    /// ms that a picture takes beside the GPU's work: planning, the way there and back.
    way: f64,
    /// Shaded points for a pixel of the body, at most.
    points: f32,
    now: f64,
    run: Option<(Draw, f64, f64)>,
    camera: f64,
    seen: Vec<Seen>,
    count: usize,
    busy: f64,
}
impl Sim {
    fn view(&self, atlas: bool, hand: bool) -> View {
        let clock = Clock { t: 0., at: 1_000., playing: true, end: None };
        let key = (self.camera * 1e6) as u64 + 1;
        View {
            key,
            camera: key,
            kind: 1,
            full: if atlas { FULL * self.points } else { FULL },
            kept: FULL,
            clock,
            cycle: atlas.then_some(Cycle { period: 4., rate: 6. }),
            still: Some(0.),
            subject: 1,
            hand,
            least: FULL * 0.8,
            rate: 15.,
            finish: 3_000.,
            live: 10.,
            single: true,
            busy: hand,
            samples: if atlas { 4 } else { 17 },
            memory: 256e6,
        }
    }
    /// `speed`: degrees a second under the reader's hand, or `None` when nobody touches it.
    fn run(&mut self, atlas: bool, ms: f64, speed: Option<f64>) {
        let end = self.now + ms;
        let mut frame = self.now;
        if speed.is_none() {
            let view = self.view(atlas, false);
            self.show(view);
        }
        while self.now < end {
            if self.now >= frame {
                frame += FRAME;
                if let Some(speed) = speed {
                    self.camera += speed * FRAME / 1_000.;
                    let view = self.view(atlas, true);
                    self.show(view);
                }
                let (camera, at, direct) = (self.camera, self.now, self.planner.direct());
                self.planner.frame(at);
                if let Some(b) = self.planner.now(at) {
                    let picture = *b.picture;
                    let moved = !direct && (picture.camera - camera).abs() > 1e-6;
                    self.seen.push(Seen { at, camera, picture, moved, blended: b.next.is_some() || self.planner.behind().is_some() });
                }
            }
            if let Some((draw, camera, done)) = self.run {
                if done <= frame {
                    self.now = self.now.max(done);
                    self.run = None;
                    self.count += 1;
                    let ms = self.cost(draw.pixels);
                    self.planner.done(draw, Picture { camera, t: draw.t, pixels: draw.pixels }, Some(ms), self.now);
                    continue;
                }
            } else if let Next::Draw(draw) = self.planner.next(self.now) {
                // Nothing takes the same time twice.
                let ms = f64::from(self.cost(draw.pixels)) * [1., 1.08, 0.94, 1.03, 0.97][self.count % 5];
                self.busy += ms;
                self.run = Some((draw, self.camera, self.now + ms + self.way * [1., 1.4, 0.7, 1.1, 0.8][self.count % 5]));
                continue;
            } else if let Next::Later(ms) = self.planner.next(self.now) {
                self.now = (self.now + ms.max(0.1)).min(frame);
                continue;
            }
            self.now = frame;
        }
    }
    fn show(&mut self, view: View) {
        if self.planner.show(view, self.now, self.run.as_ref().map(|r| &r.0)) {
            self.run = None;
        }
    }
    fn cost(&self, pixels: f32) -> f32 {
        self.gpu[0] + self.gpu[1] * pixels / FULL
    }
}
/// How far each step from one picture to the next is from the time between them, in ms: the largest.
/// Says which, if there is one of more than two display frames.
fn uneven(seen: &[Seen]) -> f64 {
    let mut changes: Vec<&Seen> = vec![];
    for s in seen {
        if changes.last().is_none_or(|l| l.picture != s.picture) {
            changes.push(s);
        }
    }
    // The first one was there before the part that is looked at: nobody knows since when.
    let changes = &changes[1.min(changes.len())..];
    for w in changes.windows(4) {
        let steps: Vec<_> = w.windows(2).map(|p| [(p[1].picture.t - p[0].picture.t) * 1e3, p[1].at - p[0].at]).collect();
        if steps[1][0] != 0. && (steps[1][0] - steps[1][1]).abs() > 34. {
            let start = seen[0].at;
            println!("    at {:.0} ms: steps of the motion and of the time {:.0?}, pixels {:.1?}", w[1].at - start, steps, w.iter().map(|s| s.picture.pixels / FULL).collect::<Vec<_>>());
        }
    }
    // A body that stands still is not uneven.
    changes.windows(2).filter(|w| w[1].picture.t != w[0].picture.t).map(|w| ((w[1].picture.t - w[0].picture.t) * 1e3 - (w[1].at - w[0].at)).abs()).fold(0., f64::max)
}

#[test]
fn what_moves_is_drawn_for_its_camera_and_its_moment() {
    let mut wrong = vec![];
    println!("{:<7}{:>7}  {:<8}{:>9}{:>9}{:>10}{:>10}{:>9}{:>10}{:>8}", "", "", "", "moved", "blended", "pictures", "uneven", "size", "behind", "GPU");
    for atlas in [true, false] {
        for whole in [15f32, 30., 60., 120.] {
            let gpu = [whole * 0.25, whole * 0.75];
            let mut sim = Sim { planner: Planner::new(), gpu, way: 0., points: 4., now: 1_000., run: None, camera: 0., seen: vec![], count: 0, busy: 0. };
            sim.run(atlas, 8_000., None);
            for (what, speed) in [("turn", Some(60.)), ("rest", None), ("fast", Some(180.)), ("later", None)] {
                (sim.seen, sim.busy, sim.count) = (vec![], 0., 0);
                let ms = 2_500.;
                sim.run(atlas, ms, speed);
                // The first moments of a turn still show what was there before.
                let begin = sim.seen[0].at + if speed.is_none() && atlas && whole > 30. { 1_800. } else { 250. + f64::from(whole) };
                let seen: Vec<Seen> = std::mem::take(&mut sim.seen).into_iter().filter(|s| s.at > begin).collect();
                let part = |f: &dyn Fn(&Seen) -> bool| seen.iter().filter(|s| f(s)).count() as f64 / seen.len() as f64;
                let (moved, blended, uneven) = (part(&|s| s.moved), part(&|s| s.blended), uneven(&seen));
                let size = seen.iter().map(|s| s.picture.pixels).fold(f32::MAX, f32::min) / FULL;
                // How old the camera of a picture is, in ms.
                let behind = speed.map_or(0., |v| seen.iter().map(|s| (s.camera - s.picture.camera) / v * 1e3).fold(0., f64::max));
                println!(
                    "{:<7}{whole:>4} ms  {what:<8}{:>7.0} %{:>7.0} %{:>8.0}/s{:>7.0} ms{:>7.0} %{behind:>7.0} ms{:>6.0} %",
                    if atlas { "atlas" } else { "guide" }, moved * 100., blended * 100., sim.count as f64 / ms * 1e3, uneven, size * 100., sim.busy / ms * 100.
                );
                let mut check = |ok: bool, text: String| {
                    if !ok {
                        wrong.push(format!("{} {whole} ms, {what}: {text}", if atlas { "atlas" } else { "guide" }));
                    }
                };
                check(blended == 0. || whole > 60., format!("{:.0} % of the frames show two pictures", blended * 100.));
                check(size >= 0.35, format!("{:.0} % of the pixels", size * 100.));
                if whole <= 60. {
                    check(moved == 0., format!("{:.0} % of the frames show a moved picture", moved * 100.));
                    // Under a hand a picture is shown at once, with the next display frame.
                    check(uneven <= if speed.is_some() { 27. } else { 18. }, format!("a step is {uneven:.0} ms off"));
                    check(behind <= 34. * 2. + 17., format!("the camera is {behind:.0} ms behind"));
                } else {
                    check(uneven <= if speed.is_some() { 60. } else { 34. }, format!("a step is {uneven:.0} ms off"));
                }
                // A body that breathes gets more than one point for a pixel where there is time for it, and
                // leaves the GPU time to rest.
                check(speed.is_some() || !atlas || size >= match whole as u32 { 15 => 2.5, 30 => 0.99, _ => 3.9 }, format!("{size:.1} points for a pixel at rest"));
                // It breathes with fifteen pictures a second, or not at all.
                let moments = seen.windows(2).filter(|w| w[0].picture.t != w[1].picture.t).count() as f64 / (seen[seen.len() - 1].at - seen[0].at) * 1e3;
                check(speed.is_some() || !atlas || if whole <= 30. { moments > 14. } else { moments == 0. }, format!("{moments:.1} moments a second at rest"));
                check(speed.is_some() || !atlas || whole > 30. || sim.busy / ms <= 0.62, format!("the GPU works {:.0} % of the time at rest", sim.busy / ms * 100.));
                // A loop that nobody touches has all its pixels soon.
                check(speed.is_some() || !atlas || size >= 0.79, format!("only {:.0} % of the pixels at rest", size * 100.));
            }
        }
    }
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

/// The scenes of a guide are views of different kinds. On a device that is quick the first picture of the
/// next one is whole; a slow one still begins with a small one.
#[test]
fn the_next_scene_begins_sharp_on_a_quick_device() {
    for (whole, sharp) in [(10., true), (400., false)] {
        let mut sim = Sim { planner: Planner::new(), gpu: [whole * 0.25, whole * 0.75], way: 0., points: 4., now: 1_000., run: None, camera: 0., seen: vec![], count: 0, busy: 0. };
        sim.run(false, 6_000., None);
        sim.run = None;
        let view = View { kind: 2, subject: 2, key: 77, ..sim.view(false, false) };
        sim.show(view);
        let first = (0..200).find_map(|i| match sim.planner.next(sim.now + f64::from(i) * 5.) { Next::Draw(d) => Some(d.pixels), _ => None }).unwrap();
        assert_eq!(first >= FULL * 0.79, sharp, "{whole} ms: {first} pixels");
    }
}

/// The laptop of a reader: 9.5 ms on the GPU, 15 in all, so says its report. It showed 9 % of the steps of a
/// motion out of time.
#[test]
fn a_laptop_that_needs_longer_than_its_gpu_stays_even() {
    for (atlas, gpu, way) in [(true, 9.5f32, 5.5), (true, 9.5, 5.5 + 1e-3), (false, 9.5, 5.5), (true, 14.5, 5.5), (true, 11.5, 5.5)] {
        let mut sim = Sim { planner: Planner::new(), gpu: [gpu * 0.25, gpu * 0.75], way, points: 1., now: 1_000., run: None, camera: 0., seen: vec![], count: 0, busy: 0. };
        sim.run(atlas, 12_000., None);
        (sim.seen, sim.busy, sim.count) = (vec![], 0., 0);
        sim.run(atlas, 20_000., None);
        let seen = std::mem::take(&mut sim.seen);
        let mut changes: Vec<&Seen> = vec![];
        for s in &seen {
            if changes.last().is_none_or(|l| l.picture != s.picture) {
                changes.push(s);
            }
        }
        let steps: Vec<f64> = changes[1..].windows(2).map(|w| ((w[1].picture.t - w[0].picture.t) * 1e3 - (w[1].at - w[0].at)).abs()).collect();
        let off = steps.iter().filter(|s| **s > 12.).count() as f64 / steps.len() as f64 * 100.;
        let rate = steps.len() as f64 / 20.;
        let gaps: Vec<i64> = changes[1..].windows(2).map(|w| ((w[1].at - w[0].at) / FRAME).round() as i64).collect();
        let turns = gaps.windows(2).filter(|g| g[0] != g[1]).count();
        println!("{} {gpu} ms: {rate:.1} pictures a second, GPU {:.0} %, {off:.0} % of the steps more than 12 ms off, largest {:.0}, the pace changes {turns} times", if atlas { "body" } else { "guide" }, sim.busy / 200., steps.iter().copied().fold(0., f64::max));
        // Turning by hand: with 15 ms in all one picture fits into each display frame, if nothing else happens.
        sim.run(atlas, 2_000., Some(60.));
        let (all, new) = (sim.seen.len(), sim.seen.windows(2).filter(|w| w[0].picture != w[1].picture).count());
        println!("    turning: {new} of {all} display frames have a new picture");
        if std::env::var("LAB").is_err() {
            assert!(off <= 3., "{off:.0} % of the steps are out of time");
            assert!(!atlas || turns <= steps.len() / 50 + 2, "the pace changes {turns} times");
            let expected = if !atlas { 25. ..61. } else if gpu <= 11. { 28. ..31. } else { 14. ..16. };
            assert!(expected.contains(&rate), "{rate:.1} pictures a second at {gpu} ms");
            assert!(!atlas || sim.busy / 200. <= 45., "the GPU works {:.0} %", sim.busy / 200.);
        }
    }
}
