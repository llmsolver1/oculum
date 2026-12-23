//! Pictures of a whole guide, made ahead of time for devices that cannot draw it. The format is in
//! the README. Runs for hours on a software driver, so it can stop at any time and go on later.
use crate::draw::Studio;
use flate2::{Compression, write::GzEncoder};
use oculum_scene::gpu::{Canvas, View};
use oculum_scene::{Camera, Frame, Scene, Script};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Instant;

pub struct Options {
    /// Empty means every step.
    pub steps: Vec<String>,
    pub size: [u32; 2],
    pub fps: f32,
    /// Pictures averaged for a moving frame and for an orbit view.
    pub samples: [u32; 2],
    pub quality: f32,
    /// Stop after this many new pictures and estimate the rest.
    pub limit: Option<usize>,
    /// Held while the GPU is in use, and released between pictures.
    pub lock: Option<PathBuf>,
    pub threads: usize,
    /// 18 views around a step instead of 48.
    pub few: bool,
}

#[derive(Default, Serialize, Deserialize)]
struct Manifest {
    schema: u32,
    scene: String,
    size: [u32; 2],
    depth_size: [u32; 2],
    steps: Vec<Entry>,
}
#[derive(Serialize, Deserialize)]
struct Entry {
    key: String,
    /// Changes when anything visible in the step changes.
    stamp: String,
    camera: Camera,
    motion: Motion,
    orbit: Orbit,
}
#[derive(Serialize, Deserialize)]
struct Motion {
    /// False for a run that stops on its last picture.
    repeat: bool,
    fps: f32,
    pictures: Vec<Picture>,
    depth: String,
}
#[derive(Serialize, Deserialize)]
struct Orbit {
    /// The moment shown, in seconds.
    time: f32,
    pictures: Vec<Picture>,
    depth: String,
}
#[derive(Clone, Serialize, Deserialize)]
struct Picture {
    file: String,
    bytes: u64,
    /// Seconds, in `motion`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    time: Option<f32>,
    /// Degrees from the step's camera, in `orbit`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    yaw: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pitch: Option<f32>,
    /// The camera of this moment, in `motion` of a step whose camera moves.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    camera: Option<Camera>,
    /// Number of its block in the depth file.
    block: u32,
    /// Range of the depth values in mm.
    near: f32,
    far: f32,
}
#[derive(Clone)]
struct Shot {
    name: String,
    time: f32,
    turn: Option<[f32; 2]>,
}

/// Every 15° at the step's own height, every 30° from above and from below.
pub const PITCHES: [(f32, u32); 3] = [(0., 24), (25., 12), (-20., 12)];
const DEPTH_STEP: u32 = 8;

fn motion(seconds: f32, once: bool, fps: f32) -> Vec<Shot> {
    let count = if seconds <= 0. { 1 } else { (seconds * fps).round() as u32 + once as u32 };
    (0..count).map(|i| Shot { name: format!("m{i:03}"), time: i as f32 / fps, turn: None }).collect()
}
/// `few`: every 30° at the step's height, and three each from above and below at the front.
fn orbit(still: f32, few: bool) -> Vec<Shot> {
    if few {
        let level = (0..12).map(|i| (i as f32 * 30., 0.));
        let tilted = [25., -20.].into_iter().flat_map(|pitch| [0., 30., 330.].map(|yaw| (yaw, pitch)));
        return level.chain(tilted).map(|(yaw, pitch)| Shot { name: format!("o{pitch:+03.0}-{yaw:03.0}"), time: still, turn: Some([yaw, pitch]) }).collect();
    }
    let ring = |(pitch, count): (f32, u32)| {
        (0..count).map(move |i| {
            let yaw = i as f32 * 360. / count as f32;
            Shot { name: format!("o{pitch:+03.0}-{yaw:03.0}"), time: still, turn: Some([yaw, pitch]) }
        })
    };
    PITCHES.into_iter().flat_map(ring).collect()
}

/// The same picture to the eye: nothing moved by more than a twentieth of a millimetre.
fn alike(a: &Frame, b: &Frame) -> bool {
    let joints = a.joints.iter().zip(&b.joints).all(|(a, b)| {
        // 200 mm from the origin is as far as anything visible gets.
        let turn = (a.q.v - b.q.v).len().min((a.q.v + b.q.v).len());
        let stretch = (a.s.diagonal - b.s.diagonal).len().max((a.s.off - b.s.off).len());
        (a.p - b.p).len() < 0.05 && turn * 200. < 0.05 && stretch * 200. < 0.05
    });
    let cuts = a.cuts.len() == b.cuts.len()
        && a.cuts.iter().zip(&b.cuts).all(|(a, b)| (a.position - b.position).abs() < 0.05 && a.width == b.width);
    let flow = a.flow.iter().zip(&b.flow).all(|(a, b)| (a - b).abs() < 0.05);
    // A camera that moves changes every pixel, near or far.
    let (c, d) = (a.camera, b.camera);
    let camera = (c.eye - d.eye).len() < 0.05 && (c.target - d.target).len() < 0.05 && (c.fov - d.fov).abs() < 0.005;
    let opacity = a.opacity.iter().zip(&b.opacity).all(|(a, b)| (a - b).abs() < 0.004);
    joints && cuts && flow && camera && opacity && a.motes == b.motes
}
/// For each frame, the first one that looks the same. Loops that go out and back need half the
/// pictures.
fn first_alike(frames: &[Frame]) -> Vec<usize> {
    let mut out: Vec<usize> = vec![];
    for (i, f) in frames.iter().enumerate() {
        out.push((0..i).find(|&j| out[j] == j && alike(&frames[j], f)).unwrap_or(i));
    }
    out
}

/// FNV-1a, enough to notice a change.
struct Stamp(u64);
impl Stamp {
    fn add(&mut self, bytes: &[u8]) {
        for b in bytes {
            self.0 = (self.0 ^ u64::from(*b)).wrapping_mul(0x100_0000_01b3);
        }
    }
}
/// Covers the shaders, the settings, the step and every part it can show.
fn stamp(scene: &Scene, script: &Script, step: usize, o: &Options) -> String {
    let mut s = Stamp(0xcbf2_9ce4_8422_2325);
    for (_, text) in oculum_scene::gpu::shaders::all() {
        s.add(text.as_bytes());
    }
    s.add(format!("{:?} {} {:?} {}", o.size, o.fps, o.samples, o.quality).as_bytes());
    s.add(serde_json::to_string(&script.steps[step]).expect("plain data").as_bytes());
    s.add(serde_json::to_string(&scene.joints).expect("plain data").as_bytes());
    let frame = script.frame(scene, step, 0., None);
    for (part, _) in scene.parts.iter().zip(&frame.opacity).filter(|(_, o)| **o > 0.) {
        s.add(serde_json::to_string(&(&part.key, part.min, part.max, &scene.materials[part.material as usize])).expect("plain data").as_bytes());
        let n = oculum_scene::format::VERTEX_BYTES;
        s.add(&scene.vertices[part.first_vertex as usize * n..][..part.vertices as usize * n]);
        for i in &scene.indices[part.first_index as usize..][..part.indices as usize] {
            s.add(&i.to_le_bytes());
        }
    }
    format!("{:016x}", s.0)
}

/// Writes to a temporary name first, so a file that exists is complete.
fn write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let part = path.with_extension("part");
    fs::write(&part, bytes).and_then(|()| fs::rename(&part, path)).map_err(|e| format!("{}: {e}", path.display()))
}
/// One byte per cell: 0 nothing, 1 to 255 from `near` to `far`.
fn pack_depth(full: &[f32], width: u32, size: [u32; 2]) -> (Vec<u8>, f32, f32) {
    let height = full.len() as u32 / width;
    let cells: Vec<f32> = (0..size[1])
        .flat_map(|y| (0..size[0]).map(move |x| (x, y)))
        .map(|(x, y)| full[((y * height + height / 2) / size[1] * width + (x * width + width / 2) / size[0]) as usize])
        .collect();
    let seen = || cells.iter().copied().filter(|d| *d > 0.);
    let (near, far) = (seen().fold(f32::MAX, f32::min), seen().fold(0., f32::max));
    if far == 0. {
        return (vec![0; cells.len()], 0., 0.);
    }
    let step = ((far - near) / 254.).max(1e-6);
    let bytes = cells.iter().map(|&d| if d > 0. { 1 + ((d - near) / step).round().min(254.) as u8 } else { 0 }).collect();
    (bytes, near, far)
}

struct Film<'a> {
    studio: Studio,
    scene: &'a Scene,
    script: &'a Script,
    out: &'a Path,
    o: &'a Options,
    canvas: Canvas,
    depth_size: [u32; 2],
    made: usize,
    spent: f32,
    bytes: u64,
}
pub fn run(scene: &Scene, script: &Script, out: &Path, view: &dyn Fn(usize, f32) -> Result<View, String>, o: &Options) -> Result<(), String> {
    let chosen: Vec<usize> = (0..script.steps.len())
        .filter(|&i| o.steps.is_empty() || o.steps.contains(&script.steps[i].key))
        .collect();
    if chosen.len() < o.steps.len() {
        return Err("--steps names a step that is not in the script".into());
    }
    let count = |i: usize| {
        let s = &script.steps[i];
        let frames: Vec<Frame> =
            motion(s.seconds, s.once, o.fps).iter().map(|m| script.frame(scene, i, m.time, None)).collect();
        first_alike(&frames).iter().enumerate().filter(|(i, f)| i == *f).count() + orbit(0., o.few).len()
    };
    let total: usize = chosen.iter().map(|&i| count(i)).sum();
    let every: usize = (0..script.steps.len()).map(count).sum();
    eprintln!("{} steps, {total} pictures", chosen.len());
    fs::create_dir_all(out).map_err(|e| e.to_string())?;
    let path = out.join("manifest.json");
    let mut manifest: Manifest =
        fs::read(&path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let depth_size = o.size.map(|v| v.div_ceil(DEPTH_STEP));
    if (manifest.schema, manifest.size) != (1, o.size) {
        manifest = Manifest { schema: 1, scene: scene.key.clone(), size: o.size, depth_size, steps: vec![] };
    }
    let studio = Studio::new();
    let canvas = studio.canvas(o.size[0], o.size[1]);
    let mut film = Film { studio, scene, script, out, o, canvas, depth_size, made: 0, spent: 0., bytes: 0 };
    let gpu = film.studio.upload(scene, &view(chosen[0], 0.)?);
    for &i in &chosen {
        let step = &script.steps[i];
        let mark = format!("{}{}", stamp(scene, script, i, o), if o.few { "-few" } else { "" });
        if manifest.steps.iter().any(|e| e.key == step.key && e.stamp == mark) {
            eprintln!("{}: up to date", step.key);
            continue;
        }
        let dir = out.join(&step.key);
        // Pictures of an older version of this step are of no use.
        if fs::read_to_string(dir.join("stamp")).ok().as_ref() != Some(&mark) {
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            write(&dir.join("stamp"), mark.as_bytes())?;
        }
        let view = |t: f32| view(i, t);
        let moving = film.set(&gpu, i, &view, "motion", motion(step.seconds, step.once, o.fps), o.samples[0])?;
        let around = match &moving {
            Some(_) => film.set(&gpu, i, &view, "orbit", orbit(step.still, o.few), o.samples[1])?,
            None => None,
        };
        let (Some(moving), Some(around)) = (moving, around) else {
            let each = film.spent / film.made.max(1) as f32;
            let size = film.bytes as f32 / film.made.max(1) as f32;
            println!("{} new pictures: {each:.1} s and {:.1} kB each", film.made, size / 1e3);
            for (what, n) in [("chosen steps", total), ("all steps", every)] {
                println!("{what}: {n} pictures, {:.1} h, {:.0} MB", n as f32 * each / 3600., n as f32 * size / 1e6);
            }
            return Ok(());
        };
        manifest.steps.retain(|e| e.key != step.key);
        manifest.steps.push(Entry {
            key: step.key.clone(),
            stamp: mark,
            // The orbit is around this one.
            camera: step.camera_at(step.still),
            motion: Motion { repeat: !step.once, fps: o.fps, pictures: moving.0, depth: moving.1 },
            orbit: Orbit { time: step.still, pictures: around.0, depth: around.1 },
        });
        let order = |e: &Entry| script.steps.iter().position(|s| s.key == e.key);
        manifest.steps.sort_by_key(order);
        write(&path, &serde_json::to_vec(&manifest).expect("plain data"))?;
        eprintln!("{}: done", step.key);
    }
    Ok(())
}
impl Film<'_> {
    /// Makes the missing pictures of one set. `None` when the limit was reached first.
    fn set(
        &mut self,
        gpu: &oculum_scene::gpu::SceneGpu,
        step: usize,
        view: &dyn Fn(f32) -> Result<View, String>,
        kind: &str,
        shots: Vec<Shot>,
        samples: u32,
    ) -> Result<Option<(Vec<Picture>, String)>, String> {
        let key = &self.script.steps[step].key;
        let dir = self.out.join(key);
        let frames: Vec<Frame> = shots.iter().map(|s| self.script.frame(self.scene, step, s.time, None)).collect();
        // Orbit views differ by camera, so each is its own.
        let from = if kind == "motion" { first_alike(&frames) } else { (0..shots.len()).collect() };
        for (i, shot) in shots.iter().enumerate().filter(|(i, _)| from[*i] == *i) {
            // The side file is written last: with it, the picture is complete.
            let side = dir.join(format!("{}.side", shot.name));
            if side.exists() {
                continue;
            }
            if self.o.limit.is_some_and(|l| self.made >= l) {
                return Ok(None);
            }
            let (color, depth, drawn) = self.draw(gpu, &frames[i], &view(shot.time)?, shot, samples)?;
            let start = Instant::now();
            let picture = self.encode(&color)?;
            let width = self.o.size[0].div_ceil(2);
            let (cells, near, far) = pack_depth(&depth, width, self.depth_size);
            write(&dir.join(format!("{}.avif", shot.name)), &picture)?;
            let mut record: Vec<u8> = [near, far].iter().flat_map(|v| v.to_le_bytes()).collect();
            record.extend(cells);
            write(&side, &record)?;
            let encoded = start.elapsed().as_secs_f32();
            self.spent += drawn + encoded;
            self.made += 1;
            self.bytes += picture.len() as u64;
            eprintln!("{key} {}: {drawn:.1} s + {encoded:.1} s, {:.1} kB", shot.name, picture.len() as f32 / 1e3);
        }
        let mut zip = GzEncoder::new(vec![], Compression::best());
        let s = &self.script.steps[step];
        let camera = |shot: &Shot| (shot.turn.is_none() && !s.shots.is_empty()).then(|| s.camera_at(shot.time));
        let mut pictures: Vec<Picture> = vec![];
        let mut blocks = 0;
        for (i, shot) in shots.iter().enumerate() {
            if from[i] != i {
                pictures.push(Picture { time: Some(shot.time), camera: camera(shot), ..pictures[from[i]].clone() });
                continue;
            }
            let side = fs::read(dir.join(format!("{}.side", shot.name))).map_err(|e| e.to_string())?;
            let number = |i: usize| f32::from_le_bytes(side[i..i + 4].try_into().expect("four bytes"));
            zip.write_all(&side[8..]).map_err(|e| e.to_string())?;
            let file = format!("{key}/{}.avif", shot.name);
            blocks += 1;
            pictures.push(Picture {
                block: blocks - 1,
                bytes: fs::metadata(self.out.join(&file)).map_err(|e| format!("{file}: {e}"))?.len(),
                file,
                time: shot.turn.is_none().then_some(shot.time),
                yaw: shot.turn.map(|t| t[0]),
                pitch: shot.turn.map(|t| t[1]),
                camera: camera(shot),
                near: number(0),
                far: number(4),
            });
        }
        let depth = format!("{key}/{kind}.depth.gz");
        write(&self.out.join(&depth), &zip.finish().map_err(|e| e.to_string())?)?;
        Ok(Some((pictures, depth)))
    }
    /// The picture, its depth, and the seconds it took without waiting for the lock or compiling.
    fn draw(&self, gpu: &oculum_scene::gpu::SceneGpu, frame: &Frame, view: &View, shot: &Shot, samples: u32) -> Result<(Vec<u8>, Vec<f32>, f32), String> {
        let held = match &self.o.lock {
            Some(path) => {
                let file = fs::File::create(path).map_err(|e| format!("{}: {e}", path.display()))?;
                file.lock().map_err(|e| e.to_string())?;
                Some(file)
            }
            None => None,
        };
        let [yaw, pitch] = shot.turn.unwrap_or_default().map(f32::to_radians);
        let view = View { camera: view.camera.orbit(yaw, pitch, 0., [0.; 2]), ..view.clone() };
        self.studio.draw(gpu, frame, &view, &self.canvas, samples);
        let seconds = self.studio.seconds.get();
        let out = (self.studio.read(self.canvas.color()), self.studio.read(self.canvas.depth()));
        drop(held);
        let depth = out.1.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect();
        Ok((out.0, depth, seconds))
    }
    fn encode(&self, rgba: &[u8]) -> Result<Vec<u8>, String> {
        let pixels: Vec<rgb::RGB8> = rgba.as_chunks::<4>().0.iter().map(|p| rgb::RGB8::new(p[0], p[1], p[2])).collect();
        let image = imgref::Img::new(&pixels[..], self.o.size[0] as usize, self.o.size[1] as usize);
        ravif::Encoder::new()
            .with_quality(self.o.quality)
            .with_speed(6)
            .with_num_threads(Some(self.o.threads))
            .encode_rgb(image)
            .map(|e| e.avif_file)
            .map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_loop_ends_before_it_repeats_and_a_run_shows_its_end() {
        let repeat = motion(8., false, 12.);
        assert_eq!((repeat.len(), repeat[95].time), (96, 95. / 12.));
        let once = motion(8., true, 12.);
        assert_eq!((once.len(), once[96].time), (97, 8.));
        assert_eq!(motion(0., false, 12.).len(), 1, "a still");
    }
    #[test]
    fn a_movement_out_and_back_is_drawn_once() {
        let (scene, script) = crate::scenes::bend();
        let frames: Vec<Frame> =
            motion(4., false, 12.).iter().map(|m| script.frame(&scene, 0, m.time, None)).collect();
        let from = first_alike(&frames);
        assert_eq!(from.len(), 48);
        assert_eq!((from[24], from[36], from[47]), (24, 12, 1), "the way back repeats the way out");
        assert_eq!(from.iter().enumerate().filter(|(i, f)| i == *f).count(), 25);
    }
    #[test]
    fn the_orbit_covers_the_circle_at_three_heights_with_unique_names() {
        let o = orbit(2., false);
        assert_eq!(o.len(), 48);
        let mut names: Vec<_> = o.iter().map(|s| s.name.clone()).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), 48);
        assert_eq!(o[1].turn, Some([15., 0.]));
        assert!(o.iter().all(|s| s.time == 2.));
        // The small set is a part of the large one.
        let few = orbit(2., true);
        assert_eq!(few.len(), 18);
        assert!(few.iter().all(|s| names.contains(&s.name)), "{:?}", few.iter().map(|s| &s.name).collect::<Vec<_>>());
    }
    #[test]
    fn packed_depth_keeps_the_range_and_marks_nothing() {
        let full: Vec<f32> = (0..64 * 48).map(|i| if i % 64 < 32 { 0. } else { 300. + (i / 64) as f32 }).collect();
        let (cells, near, far) = pack_depth(&full, 64, [16, 12]);
        assert_eq!((cells.len(), near, far), (192, 302., 346.));
        assert!(cells.chunks(16).all(|r| r[..8].iter().all(|&c| c == 0) && r[8..].iter().all(|&c| c > 0)));
        let back = near + (cells[15 + 16 * 5] - 1) as f32 / 254. * (far - near);
        assert!((back - full[(5 * 4 + 2) * 64 + 62]).abs() < 0.2);
        assert_eq!(pack_depth(&[0.; 16], 4, [2, 2]), (vec![0; 4], 0., 0.));
    }
}
