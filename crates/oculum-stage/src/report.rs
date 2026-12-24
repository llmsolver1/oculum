//! The performance report: what a reader can send us from a device that we do not have. Plain text;
//! it leaves the device only if the reader pastes it somewhere.
use serde::{Deserialize, Serialize};
use std::fmt::Write as _;

/// Short tests that run when the report is asked for. Times in ms, the middle of some runs.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Tests {
    /// A submission with nothing in it: the way to the GPU and back.
    pub way: f32,
    /// One picture of the open guide at the size of the stage, and at half of its pixels.
    pub whole: f32,
    pub half: f32,
    /// The same without the pattern of the tissue.
    pub plain: Option<f32>,
    /// The same after a second without work, and after a second of nothing but work.
    pub cold: f32,
    pub warm: f32,
    /// CPU time to plan it and to write its commands.
    pub cpu: f32,
    /// GB/s when copying textures.
    pub copy: f32,
    /// ms of each pass of the whole picture.
    pub passes: Vec<(String, f32)>,
}

/// A picture that came on the stage.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Past {
    /// ms on some clock.
    pub at: u64,
    pub kpx: f32,
    pub sample: u32,
    /// GPU time, and the time from its beginning to its end.
    pub ms: f32,
    pub wall: f32,
    /// Its time was used to judge the device.
    pub counted: bool,
    /// What the view did: rests, plays, turned.
    pub moves: String,
    /// What it was a view of.
    pub view: String,
    /// The moment it shows, in ms of the view's clock, and how much later than planned it was ready.
    pub t: f64,
    pub late: f32,
}
/// Pictures of each kind that the report keeps. Without that a minute of breathing pushes out every
/// picture of a turn.
const KEPT: usize = 20;
/// Adds a picture to the last ones.
pub fn keep(history: &mut std::collections::VecDeque<Past>, past: Past) {
    if history.iter().filter(|p| p.moves == past.moves).count() >= KEPT && let Some(i) = history.iter().position(|p| p.moves == past.moves) {
        history.remove(i);
    }
    history.push_back(past);
}
/// Whether a new picture of a motion came out of step: its moment and the time since the one before do not
/// go together. `None`: it shows the moment that was there already, only better.
pub fn uneven(moments_ms: f64, passed_ms: f64) -> Option<bool> {
    (moments_ms.abs() > 0.01).then(|| (moments_ms - passed_ms).abs() > 25.)
}

/// What the renderer knows about the device and its own work.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Facts {
    pub adapter: String,
    pub features: String,
    pub limits: String,
    pub scene: String,
    pub stage: [u32; 2],
    pub points: [u32; 2],
    pub detail: f32,
    pub level: String,
    /// Expected ms that do not depend on the size, and for a megapixel.
    pub line: Option<[f32; 2]>,
    /// The last picture: thousand pixels, samples.
    pub picture: [f32; 2],
    /// While something moved lately: pictures a second, thousand pixels, share of time at work.
    pub playing: Option<[f32; 3]>,
    /// Coverage samples at the edges of the atlas's structures. `?edges=off` compares with one.
    pub edges: u32,
    /// Every picture is drawn for the camera and the moment it is shown at.
    pub direct: bool,
    /// Expected ms at full size, and at the size of pictures that move.
    pub expects: Option<[f32; 2]>,
    /// Display frames lately: all, with a moved picture, with more than one picture.
    pub frames: [u32; 3],
    /// While the reader's hand moved the view lately: display frames, and how many of them showed a new
    /// picture. And ms from the page's message to that picture: the middle, and the longest.
    pub hand: [u32; 2],
    pub lag: Option<[f32; 2]>,
    /// The processor draws: ms of its last picture. Then most of the rest is unknown.
    pub processor: Option<f32>,
    /// MB on the GPU: models of the body, of the guides.
    pub memory: [f32; 2],
    /// Pictures of a motion lately, and those that were not in step with the time.
    pub steps: [u32; 2],
    /// The last pictures, the oldest first.
    pub history: Vec<Past>,
    pub tests: Option<Tests>,
}

/// What limits the device, in words, from the tests.
pub fn limit(t: &Tests) -> String {
    let share = |part: f32| (part / t.whole.max(0.01) * 100.).clamp(0., 100.);
    // Two sizes give the part that does not depend on pixels.
    let pixels = 2. * (t.whole - t.half).max(0.);
    let fixed = share(t.whole - pixels);
    let mut out = if t.cpu > t.whole {
        "the CPU: planning a picture takes longer than drawing it".to_owned()
    } else if fixed > 55. {
        format!("triangles: {fixed:.0} % of the time does not depend on the number of pixels")
    } else {
        match t.plain.map(|plain| share(t.whole - plain)) {
            Some(pattern) if pattern > 35. => format!("shading: the pattern of the tissue alone takes {pattern:.0} %"),
            _ if t.copy > 0. && t.copy < 20. => format!("pixels, probably memory: it copies only {:.0} GB/s", t.copy),
            _ => format!("pixels: {:.0} % of the time grows with their number", 100. - fixed),
        }
    };
    if t.cold > 1.4 * t.warm {
        let _ = write!(out, ". After a rest it is {:.1} times slower: its clock falls", t.cold / t.warm.max(0.01));
    }
    out
}

/// The kind of an iPad, from its screen in points: a browser there says that it is a Mac. `touch`: points
/// that it can feel. Screens of the same size stay together, because nothing tells them apart.
pub fn tablet(platform: &str, touch: u32, screen: [u32; 2]) -> Option<&'static str> {
    if !(platform == "iPad" || platform == "MacIntel" && touch > 1) {
        return None;
    }
    let [a, b] = screen;
    Some(match (a.max(b), a.min(b)) {
        (1376, 1032) => "iPad Pro 13 inches (M4 or newer)",
        (1366, 1024) => "iPad Pro 12.9 inches or iPad Air 13 inches",
        (1210, 834) => "iPad Pro 11 inches (M4 or newer)",
        (1194, 834) => "iPad Pro 11 inches",
        (1180, 820) => "iPad Air 10.9 or 11 inches, or iPad of the 10th generation or newer",
        (1133, 744) => "iPad mini of the 6th generation or newer",
        (1112, 834) => "iPad Air of the 3rd generation or iPad Pro 10.5 inches",
        (1080, 810) => "iPad of the 7th to 9th generation",
        (1024, 768) => "an older iPad or iPad mini",
        _ => "an iPad of unknown kind",
    })
}

impl Facts {
    /// `page`: lines that only the page knows, such as the browser.
    pub fn text(&self, page: &[(&str, String)]) -> String {
        let mut out = String::from("OCULUM performance report\n");
        let mut line = |name: &str, value: String| {
            if !value.is_empty() {
                let _ = writeln!(out, "{name}: {value}");
            }
        };
        for (name, value) in page {
            line(name, value.clone());
        }
        line("Drawn by", match self.processor {
            Some(ms) => format!("the processor, without a GPU: {ms:.0} ms for the last picture"),
            None => "the GPU (WebGPU)".into(),
        });
        line("Adapter", self.adapter.clone());
        line("Features", self.features.clone());
        if self.processor.is_none() && !self.adapter.is_empty() {
            line("GPU notes times", if self.features.contains("TIMESTAMP_QUERY") { "yes" } else { "no: times are measured from outside" }.into());
        }
        line("Limits", self.limits.clone());
        line("View", self.scene.clone());
        if self.memory.iter().any(|mb| *mb > 0.) {
            line("Models on the GPU", format!("{:.0} MB of the body, {:.0} MB of guides", self.memory[0], self.memory[1]));
        }
        line("Stage", format!("{} x {} pixels for {} x {} points", self.stage[0], self.stage[1], self.points[0], self.points[1]));
        if self.processor.is_some() {
            // Nothing of the rest is known or true without a GPU.
            line("Last picture", format!("{:.0} thousand pixels, {:.0} samples", self.picture[0], self.picture[1]));
            return out;
        }
        line("Detail", format!("{:.2}, {}", self.detail, self.level));
        if let Some([fixed, slope]) = self.line {
            line("Expected time", format!("{fixed:.1} ms and {slope:.1} ms for a megapixel"));
        }
        let share = |part: u32, of: u32| 100. * part as f32 / of.max(1) as f32;
        let expected = self.expects.map_or(String::new(), |[full, moving]| format!(", {full:.0} ms at full size, {moving:.0} ms while it moves"));
        line("Mode", format!("{}{expected}", if self.direct { "direct" } else { "bridge" }));
        line("Edges of the atlas", match self.edges {
            0 => String::new(),
            1 => "one sample (?edges=off)".into(),
            n => format!("{n} samples; open the address with ?edges=off for the time with one"),
        });
        line("Display frames", format!("{}, {:.0} % with a moved picture, {:.0} % with several", self.frames[0], share(self.frames[1], self.frames[0]), share(self.frames[2], self.frames[0])));
        if self.hand[0] > 0 {
            line("Turning by hand", format!("{} display frames, {:.0} % with a new picture", self.hand[0], share(self.hand[1], self.hand[0])));
        }
        if let Some([middle, longest]) = self.lag {
            line("From the hand to the picture", format!("{middle:.0} ms, {longest:.0} ms at most, without the time the browser takes to report the finger and to show the picture"));
        }
        line("Steps of motion", format!("{}, {:.0} % uneven", self.steps[0], share(self.steps[1], self.steps[0])));
        line("Last picture", format!("{:.0} thousand pixels, {:.0} samples", self.picture[0], self.picture[1]));
        if let Some([rate, size, usage]) = self.playing {
            line("While moving", format!("{rate:.0} pictures a second, {size:.0} thousand pixels, GPU at work {:.0} %", usage * 100.));
        }
        if let Some(first) = self.history.first() {
            line("Last pictures", "seconds, thousand pixels, sample, GPU ms, ms in all, ms later than planned, moment, what it did, view".into());
            for p in &self.history {
                let rest = if p.counted { "" } else { ", not counted" };
                line("  ", format!("{:.2}, {:.0}, {}, {:.1}, {:.1}, {:.0}, {:.0}, {}, {}{rest}", p.at.saturating_sub(first.at) as f32 / 1e3, p.kpx, p.sample, p.ms, p.wall, p.late, p.t, p.moves, p.view));
            }
        }
        match &self.tests {
            None => line("Tests", "not run: open a guide with a 3D model, then copy the report again".into()),
            Some(t) if t.half <= 0. => {
                line("One picture", format!("{:.0} ms: too slow for the other tests", t.whole));
                line("Planning on the CPU", format!("{:.1} ms", t.cpu));
                line("Passes", t.passes.iter().map(|(name, ms)| format!("{name} {ms:.0}")).collect::<Vec<_>>().join(", "));
            }
            Some(t) => {
                line("One picture", format!("{:.1} ms, at half the pixels {:.1} ms", t.whole, t.half));
                if let Some(plain) = t.plain {
                    line("Without the pattern", format!("{plain:.1} ms"));
                }
                line("After a rest and after work", format!("{:.1} ms, {:.1} ms", t.cold, t.warm));
                line("Planning on the CPU", format!("{:.1} ms", t.cpu));
                line("Empty submission", format!("{:.2} ms", t.way));
                line("Copying", format!("{:.1} GB/s", t.copy));
                line("Passes", t.passes.iter().map(|(name, ms)| format!("{name} {ms:.1}")).collect::<Vec<_>>().join(", "));
                line("Limited by", limit(t));
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_names_what_limits_the_device() {
        let t = Tests { whole: 60., half: 34., plain: Some(50.), warm: 60., cold: 62., cpu: 2., copy: 30., ..Default::default() };
        assert!(limit(&t).starts_with("pixels: 87 %"), "{}", limit(&t));
        assert!(limit(&Tests { half: 55., ..t.clone() }).starts_with("triangles: 83 %"));
        assert!(limit(&Tests { plain: Some(30.), ..t.clone() }).starts_with("shading"));
        assert!(limit(&Tests { copy: 9., ..t.clone() }).contains("9 GB/s"));
        assert!(limit(&Tests { cpu: 90., ..t.clone() }).starts_with("the CPU"));
        assert!(limit(&Tests { cold: 150., ..t }).ends_with("After a rest it is 2.5 times slower: its clock falls"));
    }

    /// Without a GPU there was no report at all, so an older iPad could tell us nothing.
    #[test]
    fn a_tablet_says_what_it_is_and_who_draws() {
        assert_eq!(tablet("MacIntel", 5, [820, 1180]), tablet("iPad", 5, [1180, 820]));
        assert!(tablet("MacIntel", 5, [1080, 810]).unwrap().contains("7th to 9th"));
        assert_eq!((tablet("MacIntel", 0, [1512, 982]), tablet("Win32", 10, [1180, 820])), (None, None));
        let old = Facts { processor: Some(212.4), stage: [1640, 1180], points: [820, 590], ..Default::default() }.text(&[]);
        assert!(old.contains("Drawn by: the processor, without a GPU: 212 ms") && !old.contains("GPU notes times"), "{old}");
        assert!(!old.contains("Mode") && !old.contains("Tests") && old.contains("Last picture"), "{old}");
        let new = Facts { adapter: "apple".into(), features: "(empty)".into(), hand: [120, 118], lag: Some([14., 31.]), memory: [88., 23.], ..Default::default() }.text(&[]);
        for part in ["Drawn by: the GPU", "GPU notes times: no", "120 display frames, 98 % with a new picture", "14 ms, 31 ms at most", "88 MB of the body, 23 MB of guides"] {
            assert!(new.contains(part), "{part}: {new}");
        }
    }

    /// Breathing goes on all the time: it must not push out the few pictures of a turn.
    #[test]
    fn the_last_pictures_of_each_kind_stay() {
        let mut all = std::collections::VecDeque::new();
        for i in 0..200u64 {
            keep(&mut all, Past { at: i, moves: if i < 5 { "turned" } else { "plays" }.into(), ..Default::default() });
        }
        let of = |kind: &str| all.iter().filter(|p| p.moves == kind).map(|p| p.at).collect::<Vec<_>>();
        assert_eq!((of("turned"), of("plays")), ((0..5).collect(), (180..200).collect()));
    }
    /// A guide that pauses gets a finer picture of the same moment. That counted as a step out of time.
    #[test]
    fn a_better_picture_of_the_same_moment_is_no_step() {
        assert_eq!([uneven(0., 480.), uneven(66.7, 66.7), uneven(66.7, 83.), uneven(66.7, 117.)], [None, Some(false), Some(false), Some(true)]);
    }

    #[test]
    fn the_text_has_a_line_for_everything_that_is_known() {
        let facts = Facts { adapter: "intel gen-9".into(), stage: [1920, 1080], points: [1920, 1080], detail: 0.3, level: "medium".into(), ..Default::default() };
        let text = facts.text(&[("App", "b1234".into()), ("Browser", String::new())]);
        assert!(text.contains("App: b1234\n") && text.contains("Adapter: intel gen-9\n") && !text.contains("Browser"));
        let past = |at, ms, counted| Past { at, kpx: 2_073.6, sample: 1, ms, wall: ms + 9., counted, moves: "plays".into(), view: "guide, step 2".into(), t: 1_250., late: 3. };
        let seen = Facts { history: vec![past(5_000, 812., false), past(5_900, 61., true)], ..facts.clone() }.text(&[]);
        assert!(seen.contains("0.00, 2074, 1, 812.0, 821.0, 3, 1250, plays, guide, step 2, not counted") && seen.contains("0.90, 2074, 1, 61.0, 70.0, 3, 1250, plays"), "{seen}");
        assert!(text.contains("Detail: 0.30, medium") && text.contains("Tests: not run"));
        let facts = Facts { tests: Some(Tests { whole: 10., half: 5.5, passes: vec![("main".into(), 7.2)], ..Default::default() }), ..facts };
        assert!(facts.text(&[]).contains("Passes: main 7.2\nLimited by: pixels"));
    }
}
