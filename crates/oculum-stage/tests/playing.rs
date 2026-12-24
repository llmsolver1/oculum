//! A step of a guide plays, and nobody touches it: is it sharp, is it smooth, is the GPU used?
//! And after a turn: how long until the picture is sharp and finished?
//!
//!     cargo test -p oculum-stage --test playing -- --nocapture
//!
//! Simulated: a GPU with a queue, a clock that falls when there is little to do, the way to the
//! GPU and back, and times rounded to 0.1 ms as Chrome rounds them.
//!
//! No figure here was measured on the device it is named after. `laptop` is the profile that
//! `stage.rs` has always used. The Intel ones are assumptions from published peak rates (24 units
//! at 1.15 GHz and 384 operations a clock for a UHD 620, 96 units and up to 2.2 TFLOPS for an Iris
//! Xe, up to 38 and 68 GB/s of memory): three million triangles take 4 ms on a UHD 620 at best, taken
//! here as 8; a megapixel needs about 7 ms of arithmetic, 3 of texture reads and 10 of memory at
//! best, taken here as 28. An Iris Xe is taken as three and a half times as fast for pixels.
use oculum_stage::{
    detail::{Auto, Detail},
    flight::{IN_FLIGHT, Meter},
    plan::{Clock, Draw, Next, Planner, View},
    tiles::{Load, Pieces, step_ms},
};
use std::collections::VecDeque;

const FRAME: f64 = 1000. / 60.;
const TRIANGLES: u32 = 3_000_000;
/// Triangles that one more tile draws again.
const TILE: u32 = 45_000;

#[derive(Clone, Copy)]
struct Device {
    name: &'static str,
    /// ms at full clock for all triangles, and for a megapixel at the highest level of detail.
    gpu: [f32; 2],
    /// Way to the GPU and back, in ms.
    way: f64,
    /// The lowest clock against the highest.
    idle: f32,
    /// Pixels of the stage, and points of the page.
    full: f32,
    points: f32,
    /// ms that the first pictures take longer, because everything in them is new.
    first: f32,
    /// What the GPU says a picture took: times this, or nothing at all.
    says: Option<f32>,
}
const DEVICES: [Device; 8] = {
    let d = Device { name: "desktop card", gpu: [0.3, 2.], way: 0.5, idle: 1., full: 2.07e6, points: 2.07e6, first: 0., says: Some(1.) };
    let uhd = Device { gpu: [8., 28.], way: 0.8, idle: 0.35, ..d };
    let xe = Device { gpu: [3., 8.], way: 0.8, idle: 0.35, ..d };
    [
        d,
        Device { name: "laptop", gpu: [1., 12.], ..d },
        Device { name: "Iris Xe, 1080p", ..xe },
        Device { name: "Iris Xe, 1440p", full: 3.2e6, points: 3.69e6, ..xe },
        Device { name: "UHD 620, 1080p", ..uhd },
        Device { name: "UHD 620, 1440p", full: 3.2e6, points: 3.69e6, ..uhd },
        Device { name: "phone", gpu: [2., 45.], full: 1.3e6, points: 0.33e6, ..d },
        Device { name: "old phone", gpu: [5., 250.], full: 1.3e6, points: 0.33e6, ..d },
    ]
};

struct Sent {
    loads: Vec<Load>,
    sent: f64,
    ms: f32,
    answer: f64,
    last: bool,
}
struct Sim {
    device: Device,
    detail: Detail,
    planner: Planner<f32>,
    pieces: Pieces,
    meter: Meter,
    now: f64,
    free: f64,
    clock: f32,
    /// Work of the GPU: from, to.
    work: Vec<(f64, f64)>,
    governed: f64,
    run: Option<(Draw, VecDeque<Load>, VecDeque<Sent>, f32)>,
    /// Finished pictures: when, pixels, sample.
    drawn: Vec<(f64, f32, u32)>,
    begun: u32,
    /// What each display frame showed: when, pixels.
    shown: Vec<(f64, f32)>,
}
impl Sim {
    fn new(device: Device, detail: Detail) -> Self {
        Self { device, detail, planner: Planner::new(), pieces: Pieces::default(), meter: Meter::default(), now: 1_000., free: 0., clock: 1., work: vec![], governed: 1_000., run: None, drawn: vec![], begun: 0, shown: vec![] }
    }
    fn busy(&self, from: f64, to: f64) -> f64 {
        self.work.iter().rev().take_while(|w| w.1 > from - 200.).map(|w| (w.1.min(to) - w.0.max(from)).max(0.)).sum::<f64>() / (to - from)
    }
    /// Looks at the use every 20 ms, as phones and laptops do.
    fn govern(&mut self) {
        while self.governed + 20. <= self.now {
            let usage = self.busy(self.governed, self.governed + 20.);
            self.governed += 20.;
            let step = if usage > 0.94 { 0.1 } else if usage < 0.6 { -0.05 } else { 0. };
            self.clock = (self.clock + step).clamp(self.device.idle, 1.);
        }
    }
    fn cost(&self, l: &Load) -> f32 {
        let [t, p] = self.device.gpu;
        t * l.triangles as f32 / TRIANGLES as f32 + p * self.detail.level().cost() * l.pixels as f32 * 1e-6
    }
    fn show(&mut self, view: View) {
        if self.planner.show(view, self.now, self.run.as_ref().map(|r| &r.0)) {
            self.run = None;
        }
    }
    fn run(&mut self, until: f64, mut view: impl FnMut(f64) -> Option<View>) {
        let mut frame = self.now;
        while self.now < until {
            self.govern();
            if self.now >= frame {
                if let Some(v) = view(self.now) {
                    self.show(v);
                }
                if let Some(blend) = self.planner.now(self.now) {
                    self.shown.push((self.now, *blend.picture));
                }
                while frame <= self.now {
                    frame += FRAME;
                }
            }
            if self.run.is_none() {
                match self.planner.next(self.now) {
                    Next::Draw(draw) => {
                        let [t, p] = self.pieces.limits(step_ms(false), draw.pixels as u32);
                        self.begun += 1;
                        let cut = |all: u32, each: u32| (0..all.div_ceil(each)).map(move |i| each.min(all - i * each));
                        let geometry = cut(TRIANGLES / 2, t).map(|triangles| Load { pass: "geometry", triangles, pixels: 0 });
                        // Each tile draws the meshes in it again (see `Pieces::TILES`).
                        let tiles = (draw.pixels as u32).div_ceil(p);
                        let again = (TRIANGLES / 2 - 12 * TILE) / tiles + TILE;
                        let light = cut(draw.pixels as u32, p).map(|pixels| Load { pass: "light", triangles: again, pixels });
                        self.run = Some((draw, geometry.chain(light).collect(), VecDeque::new(), 0.));
                    }
                    Next::Later(ms) => {
                        self.now = (self.now + ms.max(0.01)).min(frame);
                        continue;
                    }
                    Next::Nothing => {
                        self.now = frame;
                        continue;
                    }
                }
            }
            let (_, left, sent, _) = self.run.as_mut().unwrap();
            if sent.len() < IN_FLIGHT && !left.is_empty() {
                let count = self.pieces.batch(left.iter().copied(), step_ms(false));
                let loads: Vec<Load> = left.drain(..count).collect();
                let last = left.is_empty();
                let start = if self.begun <= 2 && self.run.as_ref().unwrap().3 == 0. && self.run.as_ref().unwrap().2.is_empty() { self.device.first } else { 0. };
                let ms = loads.iter().map(|l| self.cost(l)).sum::<f32>() / self.clock + start;
                let from = (self.now + self.device.way * 0.5).max(self.free);
                self.free = from + f64::from(ms);
                self.work.push((from, self.free));
                let sent = Sent { loads, sent: self.now, ms, answer: self.free + self.device.way * 0.5, last };
                self.run.as_mut().unwrap().2.push_back(sent);
                continue;
            }
            let done = sent.pop_front().unwrap();
            self.now = self.now.max(done.answer);
            // Both ends are rounded, so a short time is often 0.
            let tick = |v: f64| (v * 10.).floor() / 10.;
            let end = done.answer - self.device.way * 0.5;
            let noted = (tick(end) - tick(end - f64::from(done.ms))) as f32;
            let ms = self.meter.read(self.device.says.map(|k| noted.max(0.) * k), done.sent, self.now);
            self.pieces.observe(&done.loads, ms);
            let run = self.run.as_mut().unwrap();
            run.3 += ms;
            if done.last {
                let (draw, _, _, ms) = self.run.take().unwrap();
                self.planner.done(draw, draw.pixels, Some(ms), self.now);
                self.drawn.push((self.now, draw.pixels, draw.sample));
            }
        }
    }
    fn view(&self, key: u64, subject: u64) -> View {
        let full = self.device.full;
        View {
            key,
            camera: key,
            kind: 1,
            full,
            kept: full,
            clock: Clock::default(),
            cycle: None,
            still: None,
            subject,
            hand: false,
            least: full.min(self.device.points * 0.8),
            rate: self.detail.rate(),
            finish: self.detail.finish(),
            live: 10.,
            single: true,
            busy: false,
            samples: self.detail.samples(17),
            memory: 256e6,
        }
    }
}

struct Result {
    /// Smallest and largest picture while the step plays, against the stage.
    size: [f32; 2],
    changes: usize,
    rate: f64,
    usage: f64,
    /// ms from the end of a turn to full size, and to the last sample.
    sharp: f64,
    finished: f64,
    /// Pictures a second while the reader turns the view, and their size in thousand pixels.
    turning: [f64; 2],
}
fn play(device: Device, detail: Detail) -> Result {
    let mut sim = Sim::new(device, detail);
    // The view opens and is looked at, then it is turned.
    let still = sim.view(1, 1);
    sim.run(4_000., |now| (now < 1_010.).then_some(still));
    let turned = sim.view(0, 1);
    let begin = sim.now;
    sim.run(begin + 2_000., |now| Some(View { key: now as u64, camera: now as u64, hand: true, ..turned }));
    let release = sim.now;
    sim.run(release + 9_000., |_| None);
    let after: Vec<_> = sim.drawn.iter().filter(|d| d.0 > release).collect();
    let sharp = after.iter().find(|d| d.1 >= device.full * 0.79).map_or(f64::INFINITY, |d| d.0 - release);
    let finished = after.last().map_or(0., |d| d.0 - release);
    let drag: Vec<_> = sim.drawn.iter().filter(|d| d.0 > begin + 500. && d.0 <= release).collect();
    let turning = [drag.len() as f64 / 1.5, drag.iter().map(|d| f64::from(d.1)).sum::<f64>() / drag.len().max(1) as f64 / 1e3];
    // The next step: its camera swings for 0.9 s, then it plays for 14 s.
    let start = sim.now;
    let step = sim.view(2, 2);
    let clock = Clock { t: 0., at: start + 100., playing: true, end: Some(14.) };
    let mut sent = false;
    sim.run(start + 14_100., |now| {
        let swings = now < start + 900.;
        let key = if swings { now as u64 } else { 2 };
        (swings || !std::mem::replace(&mut sent, true)).then_some(View { key, camera: key, clock, ..step })
    });
    let plays: Vec<_> = sim.drawn.iter().filter(|d| d.0 > start + 300.).collect();
    let sizes: Vec<f32> = plays.iter().map(|d| d.1 / device.full).collect();
    Result {
        size: [sizes.iter().copied().fold(9., f32::min), sizes.iter().copied().fold(0., f32::max)],
        changes: sizes.windows(2).filter(|w| w[0] != w[1]).count(),
        rate: plays.len() as f64 / 13.8,
        usage: sim.busy_all(start + 300., sim.now),
        sharp,
        finished,
        turning,
    }
}
impl Sim {
    fn busy_all(&self, from: f64, to: f64) -> f64 {
        self.work.iter().map(|w| (w.1.min(to) - w.0.max(from)).max(0.)).sum::<f64>() / (to - from)
    }
}
/// The detail that a device ends with by itself.
fn automatic(device: Device) -> Detail {
    let mut auto = Auto::default();
    for i in 0..3 {
        let ms = device.gpu[0] + device.gpu[1] * device.full * 1e-6 * auto.detail().level().cost();
        auto.judge(ms, 100_000. * f64::from(i));
    }
    auto.detail()
}

#[test]
fn a_step_that_plays_is_sharp_and_uses_the_gpu() {
    println!("{:<16} {:<7} {:>13} {:>8} {:>9} {:>6} {:>8} {:>9} {:>20}", "device", "detail", "size", "changes", "pictures", "GPU", "sharp", "finished", "turning");
    let mut wrong = vec![];
    for device in DEVICES {
        for (kind, detail) in [("middle", Detail::default()), ("auto", automatic(device))] {
            let r = play(device, detail);
            println!(
                "{:<16} {:<7} {:>4.0} to {:>3.0} % {:>8} {:>7.1}/s {:>4.0} % {:>5.0} ms {:>6.0} ms {:>5.0}/s, {:>4.0} kpx",
                device.name, format!("{kind} {:.1}", detail.0), r.size[0] * 100., r.size[1] * 100., r.changes, r.rate, r.usage * 100., r.sharp, r.finished, r.turning[0], r.turning[1]
            );
            let mut check = |ok: bool, what: &str| {
                if !ok {
                    wrong.push(format!("{} ({kind}): {what}", device.name));
                }
            };
            let least = (device.points * 0.8 / device.full).min(1.);
            // Direct pictures of something that moves may have 60 % of the pixels along each side.
            let least = least.min(0.355);
            check(r.size[0] >= least * 0.99, "softer than allowed");
            check(r.changes <= 1, "the size changes while it plays");
            let slow = device.name == "old phone";
            // The slowest laptop with the largest stage needs cheaper pictures, not other rules.
            let least_rate = if slow { 7. } else if device.name == "UHD 620, 1440p" { 10. } else { 14. };
            check(kind == "middle" || r.rate >= least_rate, "too few pictures");
            // Where it cannot reach the rate of the screen, it has to be at work.
            check(r.rate > 45. || (0.5..=0.93).contains(&r.usage), "the GPU is not used well");
            check(r.sharp < if slow { 700. } else { 500. }, "not sharp half a second after a turn");
            check(r.turning[0] >= 3., "nothing new comes while a hand turns it");
            check(r.turning[1] * 1e3 >= f64::from(least * device.full) * 0.99, "it is too soft while the hand turns it");
        }
    }
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

/// Between two movements of a step nothing changes: no new pictures of the same thing, but better
/// ones, and the GPU rests.
#[test]
fn a_pause_in_a_step_becomes_a_finished_picture() {
    let mut sim = Sim::new(DEVICES[3], Detail::default());
    let still = sim.view(1, 1);
    sim.run(4_000., |now| (now < 1_010.).then_some(still));
    let start = sim.now;
    let step = View { clock: Clock { t: 0., at: start, playing: true, end: Some(9.) }, ..sim.view(2, 2) };
    sim.show(step);
    sim.planner.quiet(vec![[3., 6.]]);
    sim.run(start + 8_900., |_| None);
    let between = |a: f64, b: f64| sim.drawn.iter().filter(|d| d.0 > start + a && d.0 <= start + b).collect::<Vec<_>>();
    assert!(between(500., 3_000.).len() > 40 && between(6_100., 8_900.).len() > 40, "it plays before and after");
    let pause = between(3_100., 6_000.);
    let most = sim.detail.samples(17);
    assert!(pause.iter().any(|d| d.2 >= 8), "the picture gains samples");
    assert!(pause.len() <= most as usize + 1, "{} pictures of something that rests", pause.len());
    assert!(sim.busy_all(start + 4_500., start + 6_000.) < 0.02, "then the GPU rests");
    // The movement goes on at once.
    let next = between(6_000., 7_000.)[0].0 - start - 6_000.;
    assert!(next < 100., "the first picture after the pause came after {next:.0} ms");
}

/// A GPU that lowers its clock while a hand turns the view must not end with ever smaller pictures.
#[test]
fn a_falling_clock_does_not_shrink_pictures_for_ever() {
    let mut sim = Sim::new(DEVICES[2], Detail::default());
    let turned = sim.view(0, 1);
    sim.run(120_000., |now| Some(View { key: now as u64, camera: now as u64, hand: true, ..turned }));
    let size = |from: f64| {
        let d: Vec<_> = sim.drawn.iter().filter(|d| d.0 > from && d.0 < from + 5_000.).map(|d| d.1).collect();
        d.iter().sum::<f32>() / d.len() as f32
    };
    let (early, late) = (size(10_000.), size(114_000.));
    println!("turning for two minutes: {:.0} kpx at first, {:.0} at the end", early / 1e3, late / 1e3);
    assert!(late > early * 0.85 && late > 1_600_000., "{early} became {late}");
}

/// Rendered once, then sharp: whatever a device does, and whatever it says about itself.
#[test]
fn nothing_soft_is_shown_after_the_first_sharp_picture() {
    let mut wrong = vec![];
    println!("{:>9} {:<18} {:>12} {:>10} {:>12} {:>12}", "full", "", "first sharp", "playing", "after a turn", "smallest");
    for whole in [60., 150., 300., 600., 1_200.] {
        for (what, first, says) in [("", 0., Some(1.)), ("1 s of first use", 1_000., Some(1.)), ("5 s of first use", 5_000., Some(1.)), ("says 10 x", 0., Some(10.)), ("no times", 0., None), ("both", 3_000., None)] {
            let device = Device { name: "", gpu: [whole * 0.3, whole * 0.7 / 2.07], way: 1., idle: 0.35, full: 2.07e6, points: 2.07e6, first, says };
            let mut sim = Sim::new(device, Detail::default());
            let least = device.full * 0.8;
            let mut check = |ok: bool, text: String| {
                if !ok {
                    wrong.push(format!("{whole} ms {what}: {text}"));
                }
            };
            // A guide opens and stands still at first.
            let begin = sim.now;
            let still = sim.view(1, 1);
            sim.show(still);
            let one = f64::from(whole);
            sim.run(begin + 6. * one + 2. * f64::from(first) + 1_500., |_| None);
            let sharp = sim.shown.iter().find(|s| s.1 >= least * 0.99).map_or(f64::INFINITY, |s| s.0 - begin);
            check(sharp <= 2. * one + 2. * f64::from(first) + 400., format!("sharp only after {sharp:.0} ms"));
            let mut turned = 0;
            let mut turn = |sim: &mut Sim, view: View, ms: f64| {
                let end = sim.now + ms;
                sim.run(end, |now| {
                    turned += 1;
                    Some(View { camera: now as u64 + turned, key: now as u64 + turned, hand: true, ..view })
                });
            };
            // A step plays, somebody turns it meanwhile and lets go.
            let clock = Clock { t: 0., at: sim.now, playing: true, end: Some(20.) };
            let step = View { clock, ..sim.view(2, 2) };
            let mut opened = vec![sim.now];
            sim.show(step);
            let from = sim.now + 1_000.;
            sim.run(from + 6_000., |_| None);
            let rate = sim.drawn.iter().filter(|d| d.0 > from).count() as f64 / 6.;
            // At a stage of 80 % of the pixels, on its own share of the GPU.
            let possible = 1_000. * 0.88 / (one * 0.86 + 5.);
            // Six seconds hold few pictures of a slow device: one more or less is a tenth.
            check(rate >= possible.min(14.) * if first > 0. { 0.6 } else { 0.7 }, format!("{rate:.1} pictures a second of {possible:.1}"));
            turn(&mut sim, step, 2_000.);
            sim.run(sim.now + 2_000., |_| None);
            // The next step, and a turn of something that rests.
            let next = sim.view(3, 3);
            opened.push(sim.now);
            sim.show(next);
            sim.run(sim.now + 3_000., |_| None);
            turn(&mut sim, next, 2_000.);
            let stop = sim.now;
            sim.show(View { key: 77, camera: 77, hand: false, ..next });
            sim.run(stop + 5. * one + 1_000., |_| None);
            let after = sim.drawn.iter().find(|d| d.0 > stop + 0.9 * one && d.1 >= device.full * 0.79).map_or(f64::INFINITY, |d| d.0 - stop);
            check(after <= 2.2 * one + 400., format!("sharp only {after:.0} ms after a turn"));
            let good = begin + sharp;
            // Where a sharp picture takes longer than 0.8 s, a new step begins with one small one.
            let opening = |at: f64| {
                (whole * 0.86 > 800. || whole >= 600. && first > 0.) && opened.iter().any(|&o| at >= o && !sim.drawn.iter().any(|d| d.0 > o && d.0 <= at && d.1 >= least * 0.99 && sim.drawn.iter().any(|e| e.0 > o && e.0 < d.0 && e.1 < least)))
            };
            let fewest = sim.shown.iter().map(|s| s.1).fold(f32::MAX, f32::min);
            check(fewest >= 59_999., format!("a first picture of {fewest} pixels"));
            let softest = sim.shown.iter().filter(|s| s.0 >= good && !opening(s.0)).map(|s| s.1).fold(f32::MAX, f32::min);
            check(softest >= device.full * 0.355, format!("it showed {:.0} thousand pixels", softest / 1e3));
            println!("{whole:>6} ms {what:<18} {sharp:>9.0} ms {rate:>8.1}/s {after:>9.0} ms {:>8.0} kpx", softest / 1e3);
        }
    }
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

/// The same for zooming and moving sideways, in a guide and in the breathing atlas, which has up to
/// four shaded points for a pixel. To the planner each is a new camera with every display frame.
#[test]
fn nothing_soft_is_shown_while_somebody_zooms_or_pans() {
    let mut wrong = vec![];
    for atlas in [false, true] {
        for whole in [60., 150., 300., 600., 1_200.] {
            for first in [0., 3_000.] {
                let device = Device { name: "", gpu: [whole * 0.3, whole * 0.7 / 2.07], way: 1., idle: 0.35, full: 2.07e6, points: 2.07e6, first, says: Some(1.) };
                let mut sim = Sim::new(device, Detail::default());
                let (one, least) = (f64::from(whole), device.full * 0.8);
                let of = |sim: &Sim, key: u64, hand: bool| {
                    let v = View { hand, camera: key, ..sim.view(1, key) };
                    if !atlas {
                        return v;
                    }
                    let clock = Clock { t: 0., at: 0., playing: true, end: None };
                    View { full: device.full * 4., clock, cycle: Some(oculum_stage::phases::Cycle { period: 4., rate: 6. }), still: Some(0.), single: true, samples: 4, ..v }
                };
                let begin = sim.now;
                let view = of(&sim, 1, false);
                sim.show(view);
                sim.run(begin + 8. * one + 2. * f64::from(first) + 2_000., |_| None);
                let good = sim.shown.iter().find(|s| s.1 >= least * 0.99).map_or(f64::INFINITY, |s| s.0);
                let mut key = 10;
                // A zoom, a rest, a movement sideways, a rest.
                for ms in [900., 1_500.] {
                    let moving = of(&sim, 1, true);
                    let end = sim.now + ms;
                    sim.run(end, |_| {
                        key += 1;
                        Some(View { key, camera: key, ..moving })
                    });
                    sim.show(View { key, camera: key, hand: false, ..moving });
                    let stop = sim.now;
                    sim.run(stop + 5. * one + 1_500., |_| None);
                    let after = // A picture of 80 % of the pixels that began with the last movement takes 0.86 of the time.
                    sim.drawn.iter().find(|d| d.0 > stop + 0.8 * one && d.1 >= least * 0.99).map_or(f64::INFINITY, |d| d.0 - stop);
                    if after > 2.3 * one + 400. {
                        wrong.push(format!("{whole} ms, atlas {atlas}: sharp only {after:.0} ms after it"));
                    }
                }
                let softest = sim.shown.iter().filter(|s| s.0 >= good).map(|s| s.1).fold(f32::MAX, f32::min);
                println!("zoom: atlas {atlas}, {whole} ms, first use {first}: at least {:.0} thousand pixels", softest / 1e3);
                if !good.is_finite() || softest < device.full * 0.355 {
                    wrong.push(format!("{whole} ms, first use {first}, atlas {atlas}: it showed {:.0} thousand pixels, good at {good:.0}", softest / 1e3));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}
