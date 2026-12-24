//! A picture of the body on the GPU of a tablet. Such a GPU draws into a small memory of its own: every
//! render pass writes its targets out, and one that goes on with them reads them back first. With four
//! samples for each pixel that costs more than the drawing.
//!
//!     cargo test -p oculum-stage --test tablet -- --nocapture
//!
//! Nothing here was measured on a tablet. Memory: published peak rates (34 GB/s for an A12, 68 for an
//! M1), of which 60 % are taken as usable. Arithmetic: scaled by published peak rates from a laptop
//! that draws the stage in 9 to 10 ms.
use oculum_stage::tiles::{Load, Pieces, step_ms};
use std::collections::VecDeque;

struct Tablet {
    name: &'static str,
    /// ms for a million triangles, and for a million pixels of light and contacts.
    gpu: [f32; 2],
    /// Usable GB a second.
    memory: f32,
}
const TABLETS: [Tablet; 2] = [Tablet { name: "A12", gpu: [4., 12.], memory: 20. }, Tablet { name: "M1", gpu: [1.2, 2.5], memory: 41. }];
const TRIANGLES: u32 = 850_000;
/// The most that a tablet gets (`Detail::pixels`).
const PIXELS: u32 = 1_600_000;
/// Colour, depth, structure and surface of one sample.
const SAMPLE: f32 = 4. + 4. + 2. + 4.;

/// ms and geometry passes of a picture, once the device is known. `joined`: pieces of one submission
/// share a pass. It answers late and says no times, as Safari does.
fn picture(t: &Tablet, samples: f32, joined: bool) -> (f32, usize, f32) {
    let mut pieces = Pieces::default();
    let mut last = (0., 0, 0.);
    for _ in 0..40 {
        let [triangles, pixels] = pieces.limits(step_ms(false), PIXELS);
        let cut = |pass, all: u32, each: u32, light: bool| {
            (0..all.div_ceil(each)).map(move |i| {
                let n = each.min(all - i * each);
                if light { Load { pass, triangles: 0, pixels: n } } else { Load { pass, triangles: n, pixels: 0 } }
            })
        };
        let mut left: VecDeque<Load> = cut("geometry", TRIANGLES, triangles, false)
            .chain(cut("contacts", PIXELS, pixels, true))
            .chain(cut("lighting", PIXELS, pixels, true))
            .chain(cut("present", PIXELS, pixels, true))
            .collect();
        let (mut whole, mut passes, mut longest) = (0f32, 0, 0f32);
        while !left.is_empty() {
            let count = pieces.batch(left.iter().copied(), step_ms(false));
            let sent: Vec<Load> = left.drain(..count).collect();
            let mut ms = 0.;
            let mut open = false;
            for load in &sent {
                let share = match load.pass { "contacts" => 0.35, "lighting" => 0.5, _ => 0.15 };
                ms += t.gpu[0] * load.triangles as f32 * 1e-6 + t.gpu[1] * share * load.pixels as f32 * 1e-6;
                if load.pass == "geometry" && !(joined && open) {
                    let targets = PIXELS as f32 * samples * SAMPLE * 1e-6 / t.memory;
                    ms += if passes == 0 { targets } else { 2. * targets };
                    passes += 1;
                    open = true;
                }
            }
            pieces.observe(&sent, ms + 0.8);
            whole += ms;
            longest = longest.max(ms);
        }
        last = (whole, passes, longest);
    }
    last
}

#[test]
fn a_tablet_turns_the_body_in_time() {
    println!("{:<5}{:>9}{:>9}{:>9}{:>12}{:>12}", "", "samples", "joined", "passes", "picture", "longest");
    let mut found = vec![];
    for t in &TABLETS {
        for (samples, joined) in [(4., false), (4., true), (1., true)] {
            let (ms, passes, longest) = picture(t, samples, joined);
            println!("{:<5}{samples:>9}{joined:>9}{passes:>9}{ms:>9.1} ms{longest:>9.1} ms", t.name);
            found.push((t.name, samples, joined, ms));
        }
    }
    let of = |name, samples, joined| found.iter().find(|f| (f.0, f.1, f.2) == (name, samples, joined)).unwrap().3;
    // One picture for each display frame, and on the older one for every second. Four samples stay
    // under the hand too: one would save a tenth to a fifth, for six more pipelines and other edges.
    assert!(of("M1", 4., true) < 16. && of("A12", 4., true) < 33., "{found:?}");
}
