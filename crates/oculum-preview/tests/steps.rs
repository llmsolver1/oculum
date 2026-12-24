//! A reader goes through a guide: is the next step there when they click?
//!
//!     cargo test -p oculum-preview --test steps -- --nocapture
//!
//! Every guide of the site that has a scene is taken as it is, so another scene needs no other test. The
//! compiler of the browser is simulated: one pipeline at a time, each as long as [`COMPILE`]. That is an
//! assumption for Windows on a laptop, not a measurement.
use oculum_scene::{
    Script,
    gpu::{Look, Prepared},
};
use oculum_stage::guide::order;
use std::{collections::HashSet, io::Read, path::Path};

/// ms for one pipeline.
const COMPILE: f64 = 400.;
/// ms for a picture of the owner's laptop, and a display frame.
const PICTURE: f64 = 10.;
const FRAME: f64 = 1_000. / 60.;

fn guides() -> Vec<(String, Script, Prepared)> {
    let packs = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../apps/web/packs");
    let mut out = vec![];
    for pack in std::fs::read_dir(packs).unwrap().map(|e| e.unwrap().path()) {
        let Ok(text) = std::fs::read_to_string(pack.join("guide.json")) else { continue };
        let script = Script::parse(&text).unwrap();
        let scene = std::fs::read_dir(&pack).unwrap().map(|e| e.unwrap().path()).find(|p| p.to_string_lossy().ends_with(".osc.gz")).expect("a guide has a scene");
        let mut raw = vec![];
        flate2::read::GzDecoder::new(&std::fs::read(scene).unwrap()[..]).read_to_end(&mut raw).unwrap();
        let (ready, ..) = Prepared::read(&raw, &script).unwrap();
        out.push((pack.file_name().unwrap().to_string_lossy().into_owned(), script, ready));
    }
    out
}

struct Browser<'a> {
    script: &'a Script,
    scene: &'a Prepared,
    have: HashSet<Look>,
    /// Whether the way between two steps is known to need pipelines, and whether steps are prepared in
    /// the order of a reader.
    now: bool,
    time: f64,
    step: usize,
}
impl Browser<'_> {
    fn needs(&self, from: usize, to: usize) -> Vec<Look> {
        let mut all = self.scene.looks(to).to_vec();
        all.extend(self.scene.way(self.script, from, to));
        let mut seen = HashSet::new();
        all.retain(|l| seen.insert(*l));
        all
    }
    /// The reader stays at a step while the others are prepared.
    fn stays(&mut self, ms: f64) {
        let end = self.time + ms;
        let count = self.script.steps.len();
        let mut line: Vec<Look> = vec![];
        for (i, to) in order(self.step, count, false).into_iter().enumerate() {
            line.extend(if self.now { self.needs(self.step, to) } else { self.scene.looks(to).to_vec() });
            if self.now && i == 0 && to + 1 < count {
                line.extend(self.needs(to, to + 1));
            }
        }
        for look in line {
            if self.time + COMPILE > end {
                break;
            }
            if self.have.insert(look) {
                self.time += COMPILE;
            }
        }
        self.time = end;
    }
    /// ms from the click to the first picture, and the pipelines that were missing.
    fn click(&mut self, to: usize) -> (f64, usize) {
        let missing = self.needs(self.step, to).into_iter().filter(|l| self.have.insert(*l)).count();
        self.step = to;
        let wait = missing as f64 * COMPILE;
        self.time += wait;
        (wait + 2. * FRAME + PICTURE, missing)
    }
}

#[test]
fn the_next_step_is_there_when_the_reader_clicks() {
    let guides = guides();
    assert!(!guides.is_empty());
    for (name, script, scene) in &guides {
        let count = script.steps.len();
        for now in [false, true] {
            let browser = || Browser { script, scene, have: scene.looks(0).iter().copied().collect(), now, time: 0., step: 0 };
            // Reading: eight seconds on each step.
            let mut b = browser();
            let read: Vec<_> = (1..count).map(|to| { b.stays(8_000.); b.click(to) }).collect();
            // Looking for something: a click every second.
            let mut b = browser();
            b.stays(20_000.);
            let fast: Vec<_> = (1..count).map(|to| { let c = b.click(to); b.stays(1_000.); c }).collect();
            // Any step from any other one after twenty seconds.
            let mut worst = (0., 0, 0, 0);
            for from in 0..count {
                for to in (0..count).filter(|to| *to != from) {
                    let mut b = browser();
                    b.click(from);
                    b.stays(20_000.);
                    let (ms, missing) = b.click(to);
                    if ms > worst.0 {
                        worst = (ms, missing, from + 1, to + 1);
                    }
                }
            }
            let line = |c: &[(f64, usize)]| c.iter().map(|c| format!("{:.0}", c.0)).collect::<Vec<_>>().join(" ");
            println!("{name}, {}\n  8 s on each step, ms to the picture: {}\n  a click every second after 20 s:     {}\n  any jump after 20 s: {:.0} ms at most, {} pipelines ({} to {})", if now { "now" } else { "before" }, line(&read), line(&fast), worst.0, worst.1, worst.2, worst.3);
            if now {
                assert!(read.iter().chain(&fast).all(|c| c.0 <= 100.), "{name}: a step is not there within 100 ms");
                assert!(worst.0 <= 1_000., "{name}: a jump takes {:.0} ms", worst.0);
            } else {
                assert!(read.iter().any(|c| c.0 > 100.), "{name}: nothing to repair here");
            }
        }
    }
}
