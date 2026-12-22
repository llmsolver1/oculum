//! Gas exchange, drawn about 400 times larger than it is and set beside the heart in the same scene:
//! an opened cluster of air spaces, a capillary along their wall, red cells in single file.
use crate::emit::Recipe;
use crate::field::{Bounds, smax, smin};
use crate::solid::Solid;
use oculum_scene::format::Joint;
use oculum_scene::math::{Quat, V3, smooth, v3};
use oculum_scene::script::{Fade, Key, Track};

/// Middle of the picture, far from the heart.
pub const AT: V3 = v3(1000., 0., 0.);
pub const CELLS: usize = 9;
const DOTS: usize = 8;
pub const SECONDS: f32 = 6.;

/// The capillary: passes below the large air space, close to its wall.
fn way(u: f32) -> V3 {
    let x = -96. + 192. * u;
    AT + v3(x, -34. + 0.0042 * x * x + 3. * (x * 0.05).sin(), 13. + 6. * (x * 0.03).cos())
}
fn along(p: V3) -> (f32, V3) {
    let mut best = (f32::MAX, 0.);
    for i in 0..=96 {
        let u = i as f32 / 96.;
        let d = (p - way(u)).len();
        if d < best.0 {
            best = (d, u);
        }
    }
    (best.1, (way((best.1 + 0.01).min(1.)) - way((best.1 - 0.01).max(0.))).unit())
}
fn cell(i: usize) -> &'static str {
    ["cell-0", "cell-1", "cell-2", "cell-3", "cell-4", "cell-5", "cell-6", "cell-7", "cell-8"][i]
}
fn dot(i: usize) -> &'static str {
    ["oxygen-0", "oxygen-1", "oxygen-2", "oxygen-3", "oxygen-4", "oxygen-5", "oxygen-6", "oxygen-7", "dioxide-0", "dioxide-1", "dioxide-2", "dioxide-3", "dioxide-4", "dioxide-5", "dioxide-6", "dioxide-7"][i]
}

pub fn joints() -> Vec<Joint> {
    let cells = (0..CELLS).map(|i| Joint { key: cell(i).into(), pivot: AT, ..Default::default() });
    cells.chain((0..DOTS * 2).map(|i| Joint { key: dot(i).into(), pivot: AT, ..Default::default() })).collect()
}

/// `first` is the number of the first of these joints in the scene.
pub fn recipes(first: u8) -> Vec<Recipe> {
    let still = |_: V3| ([0; 4], [1., 0., 0., 0.]);
    let mut out = vec![];
    // Air spaces: one large, others around it, all open to each other and to the viewer.
    let rooms: [(V3, f32); 8] = [
        (v3(0., 18., 0.), 46.), (v3(-62., 34., -14.), 34.), (v3(60., 36., -12.), 35.), (v3(-34., 78., -22.), 34.), (v3(32., 80., -20.), 33.),
        (v3(0., 34., -58.), 34.), (v3(-92., -8., -34.), 26.), (v3(94., -4., -32.), 27.),
    ];
    let b = Bounds::new(AT + v3(-126., -62., -96.), AT + v3(126., 118., 44.));
    let wall = Solid::new(b, move |p| {
        let q = p - AT;
        let mut d = f32::MAX;
        for (c, r) in rooms {
            d = smin(d, (q - c).len() - r, 5.);
        }
        // Thin septa, softly folded.
        let fold = 0.5 * ((q.x * 0.21).sin() * (q.y * 0.19 + 1.).sin() * (q.z * 0.23 + 2.).sin());
        let shell = smax(d + fold - 1.7, -(d + fold) - 1.1, 0.8);
        smax(shell, q.z - 14. + 0.0016 * (q.x * q.x + (q.y - 30.) * (q.y - 30.)), 1.2)
    });
    out.push(Recipe::new("alveolar-wall", "alveolus", wall.baked(0.9), still).fine(1.1, 0.06).bends(8.));
    let area = Bounds::new(AT + v3(-104., -52., -8.), AT + v3(104., 24., 34.));
    let tube = |r: f32| Solid::new(area, move |p| {
        let (u, _) = along(p);
        (p - way(u)).len() - r - 0.5 * (u * 40.).sin()
    });
    // Its near side is taken away, so that the cells can be seen.
    let (outer, inner) = (tube(12.4), tube(11.2));
    let open = Solid::new(area, move |p| {
        let (u, _) = along(p);
        smax(smax(outer.at(p), -inner.at(p), 0.3), (p - way(u)).z - 3.5, 0.6)
    });
    out.push(Recipe::new("capillary-wall", "capillary", open.baked(0.6), still).fine(0.8, 0.05).bends(6.).along(|p| along(p).1));
    // Discs hollowed on both sides, 8 µm wide.
    let disc = |r: f32| Solid::new(Bounds::new(AT - v3(r + 1., 5., r + 1.), AT + v3(r + 1., 5., r + 1.)), move |p| {
        let q = p - AT;
        let s = q.x.hypot(q.z) / r;
        let half = r * (0.16 + 0.95 * s * s * (1. - 0.72 * s * s)) * (1. - s.powi(10)).max(0.).sqrt() * 0.52;
        (q.y.abs() - half).max((s - 1.) * r) * 0.7
    });
    for i in 0..CELLS {
        let j = first + i as u8;
        for (name, material) in [("dark", "blood-venous"), ("bright", "blood-arterial")] {
            out.push(Recipe::new(&format!("{}-{name}", cell(i)), material, disc(8.6), move |_| ([j, 0, 0, 0], [1., 0., 0., 0.])).fine(0.5, 0.03));
        }
    }
    for i in 0..DOTS * 2 {
        let j = first + (CELLS + i) as u8;
        out.push(Recipe::new(dot(i), if i < DOTS { "oxygen" } else { "carbon-dioxide" }, Solid::ball(AT, if i < DOTS { 1.5 } else { 1.7 }), move |_| ([j, 0, 0, 0], [1., 0., 0., 0.])).fine(0.45, 0.02));
    }
    out
}

/// Every cell moves on by one place in a loop, so the row never ends.
pub fn motion() -> (Vec<Track>, Vec<Fade>) {
    const N: usize = 24;
    let (mut tracks, mut fades) = (vec![], vec![]);
    let red = |u: f32| smooth((u - 0.36) / 0.26);
    for i in 0..CELLS {
        let at = |s: f32| (i as f32 + s) / CELLS as f32;
        let keys = (0..=N).map(|k| {
            let s = k as f32 / N as f32;
            let u = at(s);
            // Cells tumble a little and lean along the vessel.
            let lean = 58. + 16. * (u * 19.).sin();
            let (_, dir) = along(way(u));
            let q = Quat::axis_deg(dir, 40. * (u * 11. + i as f32).sin()) * Quat::axis_deg(V3::Z, lean + dir.y.atan2(dir.x).to_degrees());
            let half = q.w.clamp(-1., 1.).acos();
            let axis = q.v.unit_or(V3::Y);
            Key { t: s * SECONDS, turn: Some([axis.x, axis.y, axis.z, (2. * half).to_degrees()]), shift: way(u) - AT, stretch: None, linear: true }
        }).collect();
        tracks.push(Track { joint: cell(i).into(), keys });
        // Dark on the way in, bright on the way out. At the ends of the row a cell fades in and out.
        let edge = |u: f32| smooth(u / 0.07) * smooth((1. - u) / 0.07);
        for (name, bright) in [("dark", false), ("bright", true)] {
            let keys = (0..=N).map(|k| {
                let s = k as f32 / N as f32;
                let u = at(s);
                // The bright cell is drawn over the dark one, which goes once it is covered.
                let share = if bright { red(u) } else if red(u) < 0.999 { 1. } else { 0. };
                [s * SECONDS, share * edge(u)]
            }).collect();
            fades.push(Fade { parts: vec![format!("{}-{name}", cell(i))], keys });
        }
    }
    for i in 0..DOTS * 2 {
        let gas = i < DOTS;
        let k = i % DOTS;
        // Oxygen crosses where the blood is still dark, from the air into a cell; carbon dioxide leaves.
        let u = 0.24 + 0.4 * k as f32 / (DOTS - 1) as f32;
        let blood = way(u) + v3(0., 0., 3.);
        let air = blood + v3(((k * 37) % 17) as f32 - 8., 44. + ((k * 23) % 13) as f32, 6.);
        let (from, to) = if gas { (air, blood) } else { (blood + v3(5., 2., 2.), air + v3(9., -6., 3.)) };
        let start = ((k * 5 + usize::from(!gas) * 3) % 11) as f32 / 11.;
        let place = |s: f32| {
            let w = (s + start).fract();
            let sway = v3((w * 23. + k as f32).sin() * 2.4, 0., (w * 19. + k as f32).cos() * 1.6) * (w * (1. - w) * 4.);
            (from.lerp(to, w) + sway, smooth(w / 0.12) * smooth((1. - w) / 0.12))
        };
        // Two keys at the moment it starts again, so that it does not fly back.
        let again = (1. - start).clamp(0.02, 0.98);
        let mut times: Vec<f32> = (0..=N).map(|k| k as f32 / N as f32).filter(|s| (s - again).abs() > 0.01).collect();
        times.extend([again - 0.004, again + 0.004]);
        times.sort_by(f32::total_cmp);
        tracks.push(Track { joint: dot(i).into(), keys: times.iter().map(|&s| Key { t: s * SECONDS, shift: place(s).0 - AT, linear: true, ..Default::default() }).collect() });
        fades.push(Fade { parts: vec![dot(i).into()], keys: times.iter().map(|&s| [s * SECONDS, place(s).1]).collect() });
    }
    (tracks, fades)
}
