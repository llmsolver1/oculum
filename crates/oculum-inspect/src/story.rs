//! The movement of a step as a list of events, to be read instead of watched.
use crate::raster::Model;
use oculum_scene::Script;
use oculum_scene::math::V3;

/// Samples per second for movement. Fast enough for mallet blows.
const RATE: f32 = 30.;

/// Some points that a joint carries, and the parts they belong to.
pub struct Group {
    pub joint: usize,
    pub name: String,
    pub parts: Vec<usize>,
    pub points: Vec<(usize, V3)>,
}
/// One group for each joint that moves something visible in a step.
pub fn groups(m: &Model, script: &Script, step: usize) -> Vec<Group> {
    let s = &script.steps[step];
    let times = [0., s.seconds * 0.25, s.seconds * 0.5, s.seconds * 0.75, s.seconds];
    let shown: Vec<f32> = times.iter().map(|&t| script.frame(m.scene, step, t, None).opacity).reduce(|a, b| a.iter().zip(b).map(|(a, b)| a.max(b)).collect()).unwrap();
    (0..m.scene.joints.len()).filter_map(|j| {
        let (mut parts, mut points) = (vec![], vec![]);
        for (i, shape) in m.shapes.iter().enumerate().filter(|(i, _)| shown[*i] > 0.) {
            let own: Vec<V3> = shape.v.iter().step_by((shape.v.len() / 300).max(1)).filter(|v| (0..4).any(|k| v.joints[k] as usize == j && v.weights[k] > 0.6)).map(|v| v.pos).collect();
            if own.len() > 2 {
                parts.push(i);
                points.extend(own.iter().step_by((own.len() / 12).max(1)).map(|p| (i, *p)));
            }
        }
        (!points.is_empty()).then(|| Group { joint: j, name: m.scene.joints[j].key.clone(), parts, points })
    }).collect()
}

#[derive(Clone, Debug)]
pub struct Move {
    pub name: String,
    pub from: f32,
    pub to: f32,
    /// Greatest distance from where it was at the start, mm.
    pub far: f32,
    /// mm per second.
    pub top: f32,
}

/// When each joint moves, how far, how fast.
pub fn moves(m: &Model, script: &Script, step: usize, groups: &[Group]) -> Vec<Move> {
    let s = &script.steps[step];
    let n = (s.seconds * RATE) as usize;
    let mut out = vec![];
    let frames: Vec<_> = (0..=n).map(|i| script.frame(m.scene, step, (i as f32 / RATE).min(s.seconds - 1e-3).max(0.), None)).collect();
    for g in groups {
        let mut open: Option<(Move, V3)> = None;
        let mut quiet = 0;
        for i in 1..=n {
            let (a, b) = (&frames[i - 1].joints[g.joint], &frames[i].joints[g.joint]);
            let d = g.points.iter().map(|(_, p)| (b.apply(*p) - a.apply(*p)).len()).fold(0., f32::max);
            let t = i as f32 / RATE;
            let here = b.apply(g.points[0].1);
            if d * RATE > 3. {
                quiet = 0;
                let (mv, start) = open.get_or_insert_with(|| (Move { name: g.name.clone(), from: t - 1. / RATE, to: t, far: 0., top: 0. }, a.apply(g.points[0].1)));
                mv.to = t;
                mv.top = mv.top.max(d * RATE);
                mv.far = mv.far.max((here - *start).len());
            } else {
                quiet += 1;
                if quiet > 5 && let Some((mv, _)) = open.take() {
                    out.push(mv);
                }
            }
        }
        out.extend(open.map(|o| o.0));
    }
    out.sort_by(|a, b| a.from.total_cmp(&b.from));
    out
}

/// The step in words.
pub fn tell(m: &Model, script: &Script, step: usize) -> String {
    use std::fmt::Write;
    let s = &script.steps[step];
    let groups = groups(m, script, step);
    let mut out = String::new();
    let far = |t: f32| { let c = s.camera_at(t); (c.eye - c.target).len() };
    let _ = writeln!(out, "## {} · {:.1} s{} · camera {:.0} mm{}", s.key, s.seconds, if s.once { ", once" } else { ", repeats" }, far(0.), if s.shots.is_empty() { String::new() } else { format!(" to {:.0} mm in {} shots", far(s.seconds), s.shots.len()) });
    let mut lines: Vec<(f32, String)> = moves(m, script, step, &groups).into_iter().map(|v| {
        let parts = &groups.iter().find(|g| g.name == v.name).unwrap().parts;
        let names: Vec<&str> = parts.iter().take(3).map(|&i| m.scene.parts[i].key.as_str()).collect();
        (v.from, format!("{:5.1}-{:<5.1} {} moves {:.0} mm, up to {:.0} mm/s  ({}{})", v.from, v.to, v.name, v.far, v.top, names.join(", "), if parts.len() > 3 { ", ..." } else { "" }))
    }).collect();
    for f in &s.fades {
        for w in f.keys.windows(2).filter(|w| (w[0][1] - w[1][1]).abs() > 0.05) {
            lines.push((w[0][0], format!("{:5.1}-{:<5.1} {} {}", w[0][0], w[1][0], if f.parts.len() > 3 { format!("{} and more", f.parts[..3].join(", ")) } else { f.parts.join(", ") }, if w[1][1] > w[0][1] { "appears" } else { "dissolves" })));
        }
    }
    for c in &s.cuts {
        if let (Some(a), Some(b)) = (c.progress.first(), c.progress.last()) {
            lines.push((a[0], format!("{:5.1}-{:<5.1} cut through {}", a[0], b[0], c.parts.join(", "))));
        }
    }
    lines.sort_by(|a, b| a.0.total_cmp(&b.0));
    for l in lines {
        let _ = writeln!(out, "  {}", l.1);
    }
    out
}
