//! Trial: a guide under a resting camera draws only the tiles that are new. Proves that the picture
//! is the one a full drawing gives, and compares what both cost.
use crate::draw::{Studio, save};
use oculum_scene::gpu::{Canvas, Lamp, SceneGpu, Slice, Tiles, View, reuse};
use oculum_scene::{Frame, Scene, Script};
use oculum_stage::store::{Facts, Key, Kind, Slots};

#[derive(Clone, Copy, PartialEq)]
enum Need {
    /// Whatever can change the pixels of a tile while the ones below stay.
    Near,
    Eye,
    Lamp,
    Look,
}
/// A finished tile, before the filters that run over the whole picture.
static TILE: Kind<Need> = Kind { name: "lit tile", needs: &[Need::Near, Need::Eye, Need::Lamp, Need::Look], from: &[] };
struct World<'a> {
    near: Vec<u64>,
    view: &'a View,
}
impl Facts<Need, usize> for World<'_> {
    fn value(&self, need: Need, tile: &usize) -> u64 {
        use std::hash::{DefaultHasher, Hash, Hasher};
        let mut hash = DefaultHasher::new();
        match need {
            Need::Near => return self.near[*tile],
            Need::Eye => format!("{:?}", self.view.camera).hash(&mut hash),
            Need::Lamp => format!("{:?}", self.view.lamp).hash(&mut hash),
            Need::Look => format!("{:?}", self.view.quality).hash(&mut hash),
        }
        hash.finish()
    }
}

/// A thirtieth of the width: 64 pixels at 1920.
fn side(width: u32) -> u32 {
    (width / 240).max(1) * 8
}
const PASSES: [&str; 10] = ["shadow", "shadow copy", "normals", "occlusion", "occlusion blur", "depth", "main", "diffusion", "bloom", "finish"];

struct Way {
    studio: Studio,
    gpu: SceneGpu,
    canvas: Canvas,
}
impl Way {
    fn new(scene: &Scene, view: &View, [w, h]: [u32; 2]) -> Way {
        let studio = Studio::new();
        let gpu = studio.upload(scene, view);
        let canvas = studio.canvas(w, h);
        Way { studio, gpu, canvas }
    }
    fn draw(&self, frame: &Frame, view: &View) -> ([f32; PASSES.len()], u64, u32) {
        self.studio.draw(&self.gpu, frame, view, &self.canvas, 1);
        let times = self.studio.cpu.borrow();
        let ms = PASSES.map(|p| times.iter().filter(|t| t.0.pass == p).map(|t| t.1).sum());
        let triangles = times.iter().map(|t| t.0.triangles).sum();
        (ms, self.studio.number.get(), triangles)
    }
}

/// `looks` moments, spread over the step, each with the one a 24th of a second later.
pub fn run(scene: &Scene, script: &Script, step: usize, view: &View, [w, h]: [u32; 2], looks: u32, out: Option<&str>) -> bool {
    let (full, kept) = (Way::new(scene, view, [w, h]), Way::new(scene, view, [w, h]));
    let shapes = reuse::Shapes::new(scene);
    let lamp = Lamp::of_step(&shapes, scene, script, step, w as f32 / h as f32);
    let mut slots = Slots::default();
    let mut after = 0;
    let mut depths: Option<reuse::Depths> = None;
    let (mut sum, mut triangles, mut share, mut worst, mut worst_share) = ([[0f32; PASSES.len()]; 2], [0u64; 2], 0f32, 0u8, 0f32);
    let (mut counted, mut compared, mut good) = (0, 0, true);
    let seconds = script.steps[step].seconds;
    for i in 0..looks {
        for (next, t) in [(false, 0.), (true, 1. / 24.)] {
            let t = (seconds - 0.05) * i as f32 / (looks - 1).max(1) as f32 + t;
            let frame = script.frame(scene, step, t, None);
            let view = View { camera: frame.camera, lamp: Some(lamp), slice: Some(Slice { triangles: 20_000_000, pixels: 100_000_000 }), ..view.clone() };
            let near = reuse::facts(&shapes, &frame, &view, [w, h], side(w), depths.as_ref());
            let world = World { near: near.tiles.clone(), view: &view };
            let stale = slots.renew((0..world.near.len()).map(|tile| Key::of(&TILE, &tile, &world)));
            let mut tiles = Tiles { side: side(w), stale: vec![false; world.near.len()], after };
            stale.iter().for_each(|&t| tiles.stale[t] = true);
            let part = stale.len() as f32 / world.near.len() as f32;
            let a = full.draw(&frame, &view);
            let b = if stale.is_empty() { ([0.; PASSES.len()], after, 0) } else { kept.draw(&frame, &View { tiles: Some(tiles), ..view.clone() }) };
            after = b.1;
            let (pa, pb) = (full.studio.read(full.canvas.color()), kept.studio.read(kept.canvas.color()));
            let most = pa.iter().zip(&pb).map(|(a, b)| a.abs_diff(*b)).max().unwrap_or(0);
            let wrong = pa.chunks(4).zip(pb.chunks(4)).filter(|(a, b)| a.iter().zip(*b).any(|(a, b)| a.abs_diff(*b) > 1)).count();
            let texels = kept.studio.read(kept.canvas.depth());
            let texels: Vec<f32> = texels.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect();
            depths = Some(reuse::Depths::new(&texels, [w, h], side(w), &near));
            compared += 1;
            if most > worst || wrong as f32 > worst_share {
                (worst, worst_share) = (worst.max(most), worst_share.max(wrong as f32));
                if let Some(out) = out {
                    save(&format!("{out}-full.png"), w, h, &pa);
                    save(&format!("{out}-kept.png"), w, h, &pb);
                }
            }
            println!("{t:6.2} s: {:4.0} % of the tiles new, largest difference {most} of 255, {wrong} pixels by more than 1", part * 100.);
            good &= most <= 2;
            if next {
                counted += 1;
                share += part;
                for (sum, one) in sum.iter_mut().zip([a.0, b.0]) {
                    sum.iter_mut().zip(one).for_each(|(s, v)| *s += v);
                }
                triangles[0] += u64::from(a.2);
                triangles[1] += u64::from(b.2);
            }
        }
    }
    println!("\n{compared} pictures compared; largest difference {worst} of 255; at most {worst_share:.0} pixels differ by more than 1");
    println!("{:.0} % of the tiles are new from one picture to the next", share / counted as f32 * 100.);
    println!("{:<16}{:>10}{:>10}", "ms", "full", "kept");
    for (i, pass) in PASSES.iter().enumerate() {
        println!("{pass:<16}{:>10.1}{:>10.1}", sum[0][i] / counted as f32, sum[1][i] / counted as f32);
    }
    let all = sum.map(|s| s.iter().sum::<f32>() / counted as f32);
    println!("{:<16}{:>10.1}{:>10.1}", "all", all[0], all[1]);
    println!("{:<16}{:>10}{:>10}", "triangles", triangles[0] / counted as u64, triangles[1] / counted as u64);
    good
}
