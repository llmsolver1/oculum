//! Pictures that were made at build time (`oculum-preview film`): which one is nearest to what
//! the stage should show, where it goes, and in which order they are loaded.
//!
//! `manifest.json` lies beside the pictures; the README of `oculum-preview` describes it. For each
//! step of a guide it lists the `motion` seen by the step's own camera, and an `orbit` at its
//! resting moment, with the camera turned by `yaw` and `pitch` degrees as the reader turns it.
//! The height of a picture is the field of view that the camera was framed for.
//!
//! The atlas has steps too: "home" and the keys of its systems. It is drawn without
//! perspective, so such a step says what it shows instead of a camera:
//! `"view": { "centre": [0, 0.9, 0], "half": 0.95 }` (metres).
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Motion,
    Orbit,
}
/// One picture, with what is needed to choose it.
#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    pub step: String,
    pub kind: Kind,
    pub t: f32,
    pub yaw: f32,
    pub pitch: f32,
    pub file: String,
}
/// What a picture of the atlas shows: its middle in metres, and half its height.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
pub struct View {
    pub centre: [f32; 3],
    pub half: f32,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Manifest {
    /// Of every picture, in pixels.
    pub size: [u32; 2],
    /// Colour around the pictures (CSS).
    pub background: Option<String>,
    /// Of the steps that belong to the atlas.
    pub views: HashMap<String, View>,
    pub pictures: Vec<Picture>,
}

/// The file. What is not used here (depths, stamps, sizes in bytes) is left out.
#[derive(Deserialize)]
struct Sheet {
    schema: u32,
    size: [u32; 2],
    #[serde(default)]
    background: Option<String>,
    steps: Vec<Entry>,
}
#[derive(Deserialize)]
struct Entry {
    key: String,
    #[serde(default)]
    view: Option<View>,
    #[serde(default)]
    motion: Option<Row>,
    #[serde(default)]
    orbit: Option<Row>,
}
#[derive(Deserialize)]
struct Row {
    pictures: Vec<Cell>,
}
#[derive(Deserialize)]
struct Cell {
    file: String,
    #[serde(default)]
    time: f32,
    #[serde(default)]
    yaw: f32,
    #[serde(default)]
    pitch: f32,
}

impl Manifest {
    pub fn parse(json: &str) -> Result<Self, String> {
        let sheet: Sheet = serde_json::from_str(json).map_err(|e| e.to_string())?;
        if sheet.schema != 1 {
            return Err(format!("unsupported schema {}", sheet.schema));
        }
        if sheet.size.contains(&0) {
            return Err("pictures without a size".into());
        }
        let mut m = Self { size: sheet.size, background: sheet.background, views: HashMap::new(), pictures: Vec::new() };
        let safe = |f: &str| !f.is_empty() && !f.starts_with('/') && !f.contains("..") && !f.contains(':') && !f.contains('\\');
        for step in sheet.steps {
            if let Some(view) = step.view {
                m.views.insert(step.key.clone(), view);
            }
            for (kind, row) in [(Kind::Motion, step.motion), (Kind::Orbit, step.orbit)] {
                for c in row.into_iter().flat_map(|r| r.pictures) {
                    if !safe(&c.file) || ![c.time, c.yaw, c.pitch].iter().all(|v| v.is_finite()) {
                        return Err(format!("{}: a picture that cannot be used", c.file));
                    }
                    m.pictures.push(Picture { step: step.key.clone(), kind, t: c.time, yaw: c.yaw, pitch: c.pitch, file: c.file });
                }
            }
        }
        Ok(m)
    }
    pub fn has(&self, step: &str) -> bool {
        self.pictures.iter().any(|p| p.step == step)
    }
}

/// What the stage should show, as far as a film can.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Look {
    /// URL of the manifest.
    pub set: String,
    pub step: String,
    /// The reader's turn, in degrees.
    pub yaw: f32,
    pub pitch: f32,
    /// Middle of the framed view on the stage (0..1), and its height in stage heights.
    pub at: [f32; 2],
    pub height: f32,
    /// Steps that are likely to follow.
    pub next: Vec<String>,
}

/// Difference between two directions, in degrees. Looking from above weighs more: such a
/// picture looks more different than one from the side.
fn turn(p: &Picture, yaw: f32, pitch: f32) -> f32 {
    let side = (p.yaw - yaw + 180.).rem_euclid(360.) - 180.;
    side.hypot((p.pitch - pitch) * 1.4)
}

/// The picture nearest to `look` at `t` seconds, among those that `has` accepts. `moves`: the
/// step is not at its resting moment.
pub fn nearest(m: &Manifest, look: &Look, t: f32, moves: bool, has: impl Fn(usize) -> bool) -> Option<usize> {
    let has = &has;
    let of = |kind: Kind| m.pictures.iter().enumerate().filter(move |(i, p)| p.kind == kind && p.step == look.step && has(*i));
    let motion = of(Kind::Motion).min_by(|a, b| (a.1.t - t).abs().total_cmp(&(b.1.t - t).abs())).map(|(i, _)| i);
    let orbit = of(Kind::Orbit).min_by(|a, b| turn(a.1, look.yaw, look.pitch).total_cmp(&turn(b.1, look.yaw, look.pitch)));
    // The motion was only taken from the front. A reader who has turned the scene keeps the turn.
    let ahead = turn(&Picture { step: String::new(), kind: Kind::Motion, t: 0., yaw: 0., pitch: 0., file: String::new() }, look.yaw, look.pitch);
    match orbit {
        Some((i, p)) if !moves || turn(p, look.yaw, look.pitch) < ahead => Some(i),
        Some((i, _)) => motion.or(Some(i)),
        None => motion,
    }
}
/// The pictures to have, most useful first: what should be on the stage now, the step's motion
/// from there on, its other sides, and the first pictures of the steps that may follow.
pub fn wanted(m: &Manifest, look: &Look, t: f32, moves: bool) -> Vec<usize> {
    let mut order: Vec<usize> = nearest(m, look, t, moves, |_| true).into_iter().collect();
    // Something of this step soon, even if the exact picture is large.
    order.extend(nearest(m, look, t, !moves, |_| true));
    let pick = |kind: Kind| m.pictures.iter().enumerate().filter(move |(_, p)| p.kind == kind && p.step == look.step);
    let mut motion: Vec<_> = pick(Kind::Motion).collect();
    // From the current moment to the end, then from the start.
    motion.sort_by(|a, b| (a.1.t < t).cmp(&(b.1.t < t)).then(a.1.t.total_cmp(&b.1.t)));
    let mut orbit: Vec<_> = pick(Kind::Orbit).collect();
    orbit.sort_by(|a, b| turn(a.1, look.yaw, look.pitch).total_cmp(&turn(b.1, look.yaw, look.pitch)));
    order.extend(motion.into_iter().chain(orbit).map(|(i, _)| i));
    for step in &look.next {
        let first = Look { step: step.clone(), yaw: 0., pitch: 0., ..look.clone() };
        order.extend(nearest(m, &first, 0., true, |_| true));
        order.extend(nearest(m, &first, 0., false, |_| true));
    }
    let mut seen = std::collections::HashSet::new();
    order.retain(|i| seen.insert(*i));
    order
}
/// How many of `wanted` fit into `memory` bytes. At least one.
pub fn affordable(m: &Manifest, wanted: &[usize], memory: f32) -> usize {
    let one = (m.size[0] * m.size[1] * 4) as f32;
    let fits = wanted.iter().enumerate().take_while(|(i, _)| (i + 1) as f32 * one <= memory);
    fits.count().max(1).min(wanted.len())
}

/// A part of a picture and where it goes: `[x, y, width, height]` in pixels of each.
pub type Piece = ([f32; 4], [f32; 4]);
/// Places a picture on a stage of `w` x `h` pixels. Its edges are stretched to the edges of the
/// stage, so there is no hard frame around it.
pub fn place(look: &Look, size: [u32; 2], [w, h]: [f32; 2]) -> Vec<Piece> {
    let [pw, ph] = size.map(|v| v as f32);
    let height = look.height.clamp(0.02, 50.) * h;
    let width = height * pw / ph;
    let (x, y) = (look.at[0] * w - width * 0.5, look.at[1] * h - height * 0.5);
    // Columns and rows: the stretched edge before, the picture, the stretched edge after.
    // They meet at whole pixels. Between pixels both would be drawn half, which shows as a line.
    let cut = |start: f32, length: f32, stage: f32, pixels: f32| {
        let end = (start + length).round();
        let start = start.round();
        let length = end - start;
        [([0., 1.], [0., start]), ([0., pixels], [start, length]), ([pixels - 1., 1.], [start + length, stage - start - length])]
    };
    let mut out = Vec::new();
    for (sy, dy) in cut(y, height, h, ph) {
        for (sx, dx) in cut(x, width, w, pw) {
            if dx[1] > 0.1 && dy[1] > 0.1 {
                out.push(([sx[0], sy[0], sx[1], sy[1]], [dx[0], dy[0], dx[1], dy[1]]));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two steps: 4 s of motion at 12 pictures a second, and an orbit every 30° at two heights.
    fn set() -> Manifest {
        let mut pictures = Vec::new();
        for step in ["a", "b"] {
            for i in 0..48 {
                pictures.push(Picture { step: step.into(), kind: Kind::Motion, t: i as f32 / 12., yaw: 0., pitch: 0., file: format!("{step}/m{i}.avif") });
            }
            for (yaw, pitch) in (0..12).flat_map(|y| [0., 25.].map(|p| (y as f32 * 30., p))) {
                pictures.push(Picture { step: step.into(), kind: Kind::Orbit, t: 0., yaw, pitch, file: format!("{step}/o{yaw}{pitch}.avif") });
            }
        }
        Manifest { size: [960, 600], background: None, views: HashMap::new(), pictures }
    }
    fn look(yaw: f32, pitch: f32) -> Look {
        Look { set: "x/manifest.json".into(), step: "a".into(), yaw, pitch, at: [0.5, 0.5], height: 1., next: vec!["b".into()] }
    }

    /// The format of `oculum-preview film`, and the `view` of the atlas.
    #[test]
    fn a_manifest_names_only_files_beside_it() {
        let one = |file: &str| {
            format!(
                r#"{{"schema": 1, "scene": "knee-replacement", "size": [960, 720], "depth_size": [120, 90], "steps": [
                {{"key": "exposure", "stamp": "1f", "camera": {{"eye": [0, 0, 9], "target": [0, 0, 0], "fov": 25, "up": [0, 1, 0]}},
                  "motion": {{"repeat": false, "fps": 12, "depth": "exposure/motion.depth.gz", "pictures": [
                    {{"file": "exposure/m000.avif", "bytes": 31000, "time": 0, "block": 0, "near": 310.5, "far": 520.1}},
                    {{"file": "exposure/m001.avif", "bytes": 31000, "time": 0.083, "block": 1, "near": 310.5, "far": 520.1}}]}},
                  "orbit": {{"time": 2.5, "depth": "exposure/orbit.depth.gz", "pictures": [
                    {{"file": "{file}", "bytes": 1, "yaw": 345, "pitch": -20, "block": 0, "near": 1, "far": 2}}]}}}},
                {{"key": "home", "view": {{"centre": [0, 0.9, 0], "half": 0.95}}, "orbit": {{"pictures": [{{"file": "home/0.avif", "yaw": 0, "pitch": 0}}]}}}}]}}"#
            )
        };
        let m = Manifest::parse(&one("exposure/o-20-345.avif")).unwrap();
        assert_eq!((m.size, m.pictures.len(), m.has("exposure"), m.has("b")), ([960, 720], 4, true, false));
        assert_eq!((m.pictures[1].kind, m.pictures[1].t), (Kind::Motion, 0.083));
        assert_eq!((m.pictures[2].kind, m.pictures[2].yaw, m.pictures[2].pitch), (Kind::Orbit, 345., -20.));
        assert_eq!(m.views["home"].half, 0.95);
        for bad in ["../a.avif", "/etc/x", "https://x/y.avif", ""] {
            assert!(Manifest::parse(&one(bad)).is_err(), "{bad}");
        }
        assert!(Manifest::parse(r#"{"schema": 2, "size": [1, 1], "steps": []}"#).is_err());
    }

    #[test]
    fn the_nearest_picture_is_shown_at_once() {
        let m = set();
        let at = |look: &Look, t, moves| &m.pictures[nearest(&m, look, t, moves, |_| true).unwrap()];
        assert_eq!((at(&look(0., 0.), 2.04, true).kind, at(&look(0., 0.), 2.04, true).t), (Kind::Motion, 2.));
        assert_eq!(at(&look(4., 2.), 2., false).yaw, 0.);
        assert_eq!(at(&look(-20., 0.), 2., false).yaw, 330., "turning left goes round");
        assert_eq!((at(&look(100., 20.), 2., true).yaw, at(&look(100., 20.), 2., true).pitch), (90., 25.), "a turned scene stays turned while it plays");
        assert_eq!(at(&look(9., 0.), 1., true).kind, Kind::Motion);
        // Only some are here yet.
        let some = nearest(&m, &look(100., 0.), 0., false, |i| m.pictures[i].yaw == 60. && m.pictures[i].step == "a").unwrap();
        assert_eq!(m.pictures[some].yaw, 60.);
        assert!(nearest(&m, &look(0., 0.), 0., false, |_| false).is_none());
    }

    #[test]
    fn what_is_seen_now_loads_first_then_motion_sides_and_the_next_step() {
        let m = set();
        let order = wanted(&m, &look(0., 0.), 1., true);
        assert_eq!(order.len(), 48 + 24 + 2, "all of this step, two of the next, nothing twice");
        let p = |i: usize| &m.pictures[order[i]];
        assert_eq!((p(0).kind, p(0).t), (Kind::Motion, 1.));
        assert_eq!((p(1).kind, p(1).yaw), (Kind::Orbit, 0.), "for a reader who turns it");
        assert_eq!((p(2).t, p(3).t), (13. / 12., 14. / 12.));
        assert_eq!(p(48).kind, Kind::Motion);
        assert!(p(49).kind == Kind::Orbit && p(72).step == "b");
        let mb = 1024. * 1024.;
        assert_eq!(affordable(&m, &order, 64. * mb), 29);
        assert_eq!((affordable(&m, &order, 1.), affordable(&m, &[], 1.)), (1, 0));
    }

    #[test]
    fn a_picture_follows_pan_and_zoom_and_reaches_every_edge() {
        let stage = [900., 620.];
        for (at, height) in [([0.5, 0.5], 1.), ([0.3, 0.7], 0.6), ([0.8, 0.2], 2.5)] {
            let look = Look { at, height, ..look(0., 0.) };
            let pieces = place(&look, [960, 600], stage);
            let middle = pieces.iter().find(|p| p.0[2] > 1. && p.0[3] > 1.).unwrap().1;
            assert!((middle[0] + middle[2] * 0.5 - at[0] * 900.).abs() <= 1. && (middle[3] - height * 620.).abs() <= 1.);
            assert!((middle[2] - 1.6 * middle[3]).abs() <= 2., "not distorted");
            assert!(pieces.iter().all(|(_, d)| d.iter().all(|v| v.fract() == 0.)), "no seams between pixels");
            // Every point of the stage is covered once.
            for (x, y) in (0..30).flat_map(|i| (0..20).map(move |j| (15. + 30. * i as f32, 15.5 + 31. * j as f32))) {
                let n = pieces.iter().filter(|(_, d)| x >= d[0] && x < d[0] + d[2] && y >= d[1] && y < d[1] + d[3]).count();
                assert_eq!(n, 1, "{x} {y}");
            }
        }
    }
}
