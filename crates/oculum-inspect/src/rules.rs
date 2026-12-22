//! What can be wrong with a step. Each rule looks at numbers a viewer would notice as a flaw.
use crate::raster::{Model, NONE, Picture, draw, placed};
use crate::story::{Group, groups};
use oculum_scene::Script;
use oculum_scene::math::{V3, v3};
use oculum_scene::script::{Frame, matches};
use rayon::prelude::*;
use std::collections::HashMap;

pub struct Flaw {
    /// Roughly how much it hurts; 1 is a clear flaw.
    pub weight: f32,
    pub rule: &'static str,
    pub from: f32,
    pub to: f32,
    pub text: String,
}

const W: usize = 240;
const H: usize = 160;
/// Pictures per second that are looked at.
const RATE: f32 = 8.;
/// The size flaws are judged at.
const SCREEN: f32 = 1080.;

struct Moment {
    t: f32,
    frame: Frame,
    pic: Picture,
    /// Pixels of each part.
    seen: Vec<u32>,
    /// For each group: fastest point in picture heights per second, mm per second, gap to tissue.
    speed: Vec<[f32; 2]>,
    gap: Vec<f32>,
}

fn cell(p: V3) -> [i32; 3] {
    [p.x, p.y, p.z].map(|v| (v / 8.).floor() as i32)
}
/// Smallest distance from each tool group to anything that is not a tool, up to 40 mm.
fn gaps(m: &Model, frame: &Frame, groups: &[Group]) -> Vec<f32> {
    let tool = |g: &Group| g.parts.iter().any(|&i| m.shapes[i].tool && frame.opacity[i] > 0.4);
    if !groups.iter().any(tool) {
        return vec![0.; groups.len()];
    }
    let mut grid: HashMap<[i32; 3], Vec<V3>> = HashMap::new();
    for (i, s) in m.shapes.iter().enumerate().filter(|(i, s)| !s.tool && frame.opacity[*i] > 0.4) {
        let _ = i;
        for v in s.v.iter().step_by(4) {
            let p = (0..4).filter(|&k| v.weights[k] > 0.).fold(V3::ZERO, |p, k| p + frame.joints[v.joints[k] as usize].apply(v.pos) * v.weights[k]);
            grid.entry(cell(p)).or_default().push(p);
        }
    }
    groups.iter().map(|g| {
        if !tool(g) {
            return 0.;
        }
        let mut best = 40f32;
        for &i in g.parts.iter().filter(|&&i| m.shapes[i].tool) {
            let v = &m.shapes[i].v;
            for v in v.iter().step_by((v.len() / 160).max(1)) {
                let p = frame.joints[g.joint].apply(v.pos);
                let c = cell(p);
                for x in -2..=2 {
                    for y in -2..=2 {
                        for z in -2..=2 {
                            for q in grid.get(&[c[0] + x, c[1] + y, c[2] + z]).into_iter().flatten() {
                                best = best.min((p - *q).len());
                            }
                        }
                    }
                }
            }
        }
        best
    }).collect()
}

/// Joins moments that share a flaw into spans of at least `least` seconds.
fn spans(list: &[(f32, bool)], least: f32) -> Vec<(f32, f32)> {
    let (mut out, mut open): (Vec<(f32, f32)>, Option<f32>) = (vec![], None);
    let mut last = 0.;
    for &(t, bad) in list {
        match (bad, open) {
            (true, None) => open = Some(t),
            (false, Some(a)) => {
                out.push((a, last));
                open = None;
            }
            _ => {}
        }
        last = t;
    }
    if let Some(a) = open {
        out.push((a, last));
    }
    out.retain(|s| s.1 - s.0 >= least);
    out
}
fn lab(c: V3) -> V3 {
    let f = |v: f32| if v > 0.008856 { v.cbrt() } else { 7.787 * v + 0.13793 };
    let (x, y, z) = (0.4124 * c.x + 0.3576 * c.y + 0.1805 * c.z, 0.2126 * c.x + 0.7152 * c.y + 0.0722 * c.z, 0.0193 * c.x + 0.1192 * c.y + 0.9505 * c.z);
    let (x, y, z) = (f(x / 0.9505), f(y), f(z / 1.089));
    v3(116. * y - 16., 500. * (x - y), 200. * (y - z))
}

fn at(v: &oculum_scene::Vertex, frame: &Frame) -> V3 {
    (0..4).filter(|&k| v.weights[k] > 0.).fold(V3::ZERO, |p, k| p + frame.joints[v.joints[k] as usize].apply(v.pos) * v.weights[k])
}
/// Connected spots of up to 60 pixels of one part that lie within one other part, less than 5 mm
/// before it: `(spot, around, pixels)`.
fn poking(pic: &Picture) -> Vec<(u16, u16, u32)> {
    let mut done = vec![false; W * H];
    let mut out = vec![];
    for start in 0..W * H {
        if done[start] || pic.id[start] == NONE {
            continue;
        }
        let own = pic.id[start];
        let (mut stack, mut n, mut around, mut edge) = (vec![start], 0u32, HashMap::<u16, u32>::new(), 0u32);
        let mut near = true;
        done[start] = true;
        while let Some(c) = stack.pop() {
            n += 1;
            let (x, y) = (c % W, c / W);
            for (dx, dy) in [(1i32, 0i32), (-1, 0), (0, 1), (0, -1)] {
                let (u, v) = (x as i32 + dx, y as i32 + dy);
                if u < 0 || v < 0 || u >= W as i32 || v >= H as i32 {
                    near = false;
                    continue;
                }
                let k = v as usize * W + u as usize;
                if pic.id[k] == own {
                    if !done[k] {
                        done[k] = true;
                        stack.push(k);
                    }
                } else {
                    edge += 1;
                    *around.entry(pic.id[k]).or_default() += 1;
                    near &= (pic.depth[k] - pic.depth[c]).abs() < 5.;
                }
            }
        }
        if (2..=60).contains(&n) && near && let Some((&o, &k)) = around.iter().max_by_key(|a| a.1) && o != NONE && k * 10 >= edge * 9 {
            out.push((own, o, n));
        }
    }
    out
}

pub fn look(m: &Model, script: &Script, step: usize) -> Vec<Flaw> {
    let s = &script.steps[step];
    let gs = groups(m, script, step);
    let count = (s.seconds * RATE) as usize;
    let end = (s.seconds - 1e-3).max(0.);
    let times: Vec<f32> = (0..=count).map(|i| (i as f32 / RATE).min(end)).collect();
    let moments: Vec<Moment> = times.par_iter().map(|&t| {
        let frame = script.frame(m.scene, step, t, None);
        let pic = draw(m, &frame, W, H);
        let mut seen = vec![0; m.shapes.len()];
        for &i in pic.id.iter().filter(|&&i| i != NONE) {
            seen[i as usize] += 1;
        }
        // A short moment later, for speeds.
        let later = script.frame(m.scene, step, (t + 1. / 30.).min(end), None);
        let dt = ((t + 1. / 30.).min(end) - t).max(1e-4);
        let still = dt < 1e-3;
        let speed = gs.iter().map(|g| {
            if still {
                return [0.; 2];
            }
            let (a, b) = (&frame.joints[g.joint], &later.joints[g.joint]);
            g.points.iter().filter(|(i, _)| frame.opacity[*i] > 0.3).fold([0f32; 2], |s, (_, p)| {
                let (p, q) = (a.apply(*p), b.apply(*p));
                let (u, v) = (pic.lens.see(p), pic.lens.see(q));
                let inside = |u: V3| u.x > 0. && u.y > 0. && u.x < W as f32 && u.y < H as f32;
                [if inside(u) || inside(v) { s[0].max((u.x - v.x).hypot(u.y - v.y) / H as f32 / dt) } else { s[0] }, s[1].max((p - q).len() / dt)]
            })
        }).collect();
        let gap = gaps(m, &frame, &gs);
        Moment { t, frame, pic, seen, speed, gap }
    }).collect();
    let mut out: Vec<Flaw> = vec![];
    let mut add = |weight: f32, rule: &'static str, from: f32, to: f32, text: String| out.push(Flaw { weight, rule, from, to, text });
    let all = (W * H) as f32;
    let share = |x: &Moment, i: usize| x.seen[i] as f32 / all;
    let name = |i: usize| m.scene.parts[i].key.as_str();
    let still = moments.iter().min_by(|a, b| (a.t - s.still).abs().total_cmp(&(b.t - s.still).abs())).unwrap();

    // ---- tools
    for (k, g) in gs.iter().enumerate().filter(|(_, g)| g.parts.iter().any(|&i| m.shapes[i].tool)) {
        let tools: Vec<usize> = g.parts.iter().copied().filter(|&i| m.shapes[i].tool).collect();
        let area = |x: &Moment| tools.iter().map(|&i| share(x, i)).sum::<f32>();
        let idle: Vec<_> = moments.iter().map(|x| (x.t, area(x) > 0.004 && x.gap[k] > 16. && x.speed[k][1] < 12.)).collect();
        for (a, b) in spans(&idle, 0.6) {
            add(1. + (b - a) * 0.3, "hovers", a, b, format!("{} hangs in the picture and touches nothing", name(tools[0])));
        }
        let middle = |x: &Moment| {
            let mut n = 0;
            for y in H * 3 / 10..H * 7 / 10 {
                for px in W * 3 / 10..W * 7 / 10 {
                    n += usize::from(tools.iter().any(|&i| x.pic.id[y * W + px] == i as u16));
                }
            }
            n as f32 / all / 0.16
        };
        let block: Vec<_> = moments.iter().map(|x| (x.t, middle(x) > 0.34)).collect();
        for (a, b) in spans(&block, 1.) {
            add(0.8 + (b - a) * 0.2, "blocks", a, b, format!("{} covers the middle of the picture", name(tools[0])));
        }
    }

    // ---- what the text points at
    let points = |x: &Moment, l: &oculum_scene::script::Label| -> u32 {
        let of = |i: usize| l.parts.iter().any(|p| matches(p, name(i)));
        let ghost = x.frame.opacity.iter().enumerate().any(|(i, &o)| o > 0.05 && o < 0.5 && of(i));
        if ghost { 60 } else { x.seen.iter().enumerate().filter(|(i, _)| of(*i)).map(|x| x.1).sum() }
    };
    if !s.labels.is_empty() {
        let least = |x: &Moment| s.labels.iter().map(|l| points(x, l)).min().unwrap_or(0);
        let best = moments.iter().max_by_key(|x| least(x)).unwrap();
        for l in &s.labels {
            let n = points(still, l);
            if n < 14 {
                let top = moments.iter().map(|x| points(x, l)).max().unwrap_or(0);
                let hint = if top < 14 { "never well seen in this step".into() } else if least(best) >= 14 { format!("all labels are seen at {:.1} s", best.t) } else { format!("no moment shows all labels; best {:.1} s", best.t) };
                add(1.5, "label", still.t, still.t, format!("`{}` points at something hidden ({n} pixels); {hint}", l.key));
            }
        }
    }

    // ---- holes and ends of the model
    let mut holes: HashMap<usize, (f32, f32)> = HashMap::new();
    for x in &moments {
        let mut n: HashMap<usize, u32> = HashMap::new();
        for (at, _) in x.pic.inside.iter().enumerate().filter(|(at, b)| **b && x.pic.id[*at] != NONE) {
            *n.entry(x.pic.id[at] as usize).or_default() += 1;
        }
        for (i, n) in n {
            let v = n as f32 / all;
            let e = holes.entry(i).or_insert((0., x.t));
            if v > e.0 {
                *e = (v, x.t);
            }
        }
    }
    for (i, (v, t)) in holes {
        if v > 0.0022 {
            add(0.6 + v * 60., "inside out", t, t, format!("{} is seen from inside over {:.1} % of the picture", name(i), v * 100.));
        }
    }
    // A flat face at the very end of a long part: there the model stops, not the body.
    for (i, p) in m.scene.parts.iter().enumerate().filter(|(i, p)| p.max.y - p.min.y > 130. && !m.shapes[*i].tool && !p.key.ends_with("-cut")) {
        for (y, side) in [(p.max.y, 1f32), (p.min.y, -1.)] {
            // Bones and muscles end by themselves near the middle; a model stops far from it.
            if y.abs() < 100. && p.max.y - p.min.y < 400. && p.min.y < 100. {
                continue;
            }
            let v = &m.shapes[i].v;
            let mut area = 0.;
            let mut rim: Vec<u32> = vec![];
            for t in &m.shapes[i].f {
                let q = t.map(|k| v[k as usize].pos);
                let n = (q[1] - q[0]).cross(q[2] - q[0]);
                if q.iter().all(|q| (q.y - y).abs() < 0.35) && n.y.abs() > 0.998 * n.len() {
                    area += n.len() * 0.5;
                    rim.extend(t);
                }
            }
            // Thin shells have a narrow edge there, solid parts a face.
            let goes_on = m.scene.parts.iter().enumerate().any(|(k, o)| k != i && o.material == p.material && ((if side > 0. { o.min.y } else { o.max.y }) - y).abs() < 5.);
            if area < 90. || goes_on {
                continue;
            }
            rim.sort_unstable();
            rim.dedup();
            // A tube that is cut open is meant to show its end; a filled face is not.
            let c = rim.iter().fold(V3::ZERO, |s, &k| s + v[k as usize].pos) * (1. / rim.len().max(1) as f32);
            let far = rim.iter().map(|&k| (v[k as usize].pos - c).len()).fold(0., f32::max);
            if area < 0.5 * std::f32::consts::PI * far * far {
                continue;
            }
            let show: Vec<_> = moments.iter().map(|x| {
                let n = rim.iter().filter(|&&k| {
                    let q = x.pic.lens.see(at(&v[k as usize], &x.frame));
                    q.x >= 0. && q.y >= 0. && q.x < W as f32 && q.y < H as f32 && {
                        let c = q.y as usize * W + q.x as usize;
                        q.z < x.pic.depth[c] + 4. && x.pic.id[c] == i as u16
                    }
                }).count();
                (x.t, x.frame.opacity[i] > 0.3 && n * 6 > rim.len())
            }).collect();
            if let Some(&(a, b)) = spans(&show, 0.).first() {
                add(1.2, "cut off", a, b, format!("{} visibly ends {}", name(i), if side > 0. { "above" } else { "below" }));
            }
        }
    }

    // ---- small islands of one part inside another, almost at its surface: something pokes through
    let mut islands: HashMap<(u16, u16), (u32, f32)> = HashMap::new();
    for x in moments.iter().step_by(2) {
        for (inner, outer, n) in poking(&x.pic) {
            let kind = |i: u16| m.scene.parts[i as usize].material;
            let family = |i: u16| name(i as usize).trim_start_matches("long-").split('-').next().unwrap_or("").to_string();
            let mark = ["stitch", "deep", "scar", "ink", "wound", "oxygen", "dioxide", "blood"].contains(&family(inner).as_str());
            let elsewhere = x.seen[inner as usize] > 2 * n + 6;
            if kind(inner) != kind(outer) && !mark && !elsewhere && family(inner) != family(outer) && !m.shapes[inner as usize].tool && !m.shapes[outer as usize].tool {
                let e = islands.entry((inner, outer)).or_insert((0, x.t));
                if n > e.0 {
                    *e = (n, x.t);
                }
            }
        }
    }
    for ((inner, outer), (n, t)) in islands {
        add(0.8 + n as f32 / 30., "pokes out", t, t, format!("{} comes through {} in a spot of {n} pixels", name(inner as usize), name(outer as usize)));
    }

    // ---- movement
    for (k, g) in gs.iter().enumerate() {
        let fast: Vec<_> = moments.iter().map(|x| (x.t, x.speed[k][0] > 2.)).collect();
        if let Some(&(a, b)) = spans(&fast, 0.).first() {
            let top = moments.iter().map(|x| x.speed[k][0]).fold(0., f32::max);
            add(0.5 + top * 0.2, "too fast", a, b, format!("{} crosses {top:.1} picture heights per second", name(g.parts[0])));
        }
    }
    let busy = |x: &Moment| gs.iter().enumerate().filter(|(k, _)| x.speed[*k][0] > 0.012).count();
    let fading = |t: f32| s.fades.iter().any(|f| f.keys.windows(2).any(|w| (w[0][1] - w[1][1]).abs() > 0.05 && t >= w[0][0] && t <= w[1][0]));
    if s.seconds > 0. {
        let dead: Vec<_> = moments.iter().map(|x| (x.t, busy(x) == 0 && !fading(x.t))).collect();
        for (a, b) in spans(&dead, 1.6) {
            // A loop may rest for three seconds to be read, a procedure shows its result at the end.
            if if s.once { b < s.seconds - 0.4 || b - a > 3.2 } else { b - a > 3. } {
                add(0.5 + (b - a) * 0.2, "standstill", a, b, "nothing moves".into());
            }
        }
    }
    for w in moments.windows(2) {
        for i in 0..m.shapes.len() {
            let (a, b) = (w[0].frame.opacity[i], w[1].frame.opacity[i]);
            let area = share(&w[0], i).max(share(&w[1], i));
            if (a - b).abs() > 0.6 && area > 0.012 {
                add(1., "pops", w[0].t, w[1].t, format!("{} {} within {:.2} s", name(i), if b > a { "appears" } else { "vanishes" }, w[1].t - w[0].t));
            }
        }
    }
    if !s.once && s.seconds > 0. {
        let (a, b) = (script.frame(m.scene, step, 0., None), script.frame(m.scene, step, end, None));
        for g in &gs {
            let d = g.points.iter().filter(|(i, _)| a.opacity[*i].max(b.opacity[*i]) > 0.1).map(|(_, p)| (a.joints[g.joint].apply(*p) - b.joints[g.joint].apply(*p)).len()).fold(0., f32::max);
            if d > 4. {
                add(1., "loop", s.seconds, s.seconds, format!("{} jumps {d:.0} mm when the step repeats", name(g.parts[0])));
            }
        }
    }

    // ---- composition, at the still moment and at the end
    for x in [still, moments.last().unwrap()] {
        let body = |at: usize| x.pic.veil[at] || x.pic.id[at] != NONE && !m.shapes[x.pic.id[at] as usize].tool;
        let on: Vec<usize> = (0..W * H).filter(|&at| body(at)).collect();
        let area = on.len() as f32 / all;
        let tall = on.last().map_or(0, |b| b / W) - on.first().map_or(0, |a| a / W);
        if area < 0.14 && tall < H * 7 / 10 {
            add(1., "small", x.t, x.t, format!("the subject fills only {:.0} % of the picture", area * 100.));
        }
        if area > 0.82 {
            add(0.8, "close", x.t, x.t, format!("the subject fills {:.0} % of the picture", area * 100.));
        }
        if !on.is_empty() {
            let c = on.iter().fold([0f32; 2], |c, &at| [c[0] + (at % W) as f32, c[1] + (at / W) as f32]).map(|v| v / on.len() as f32);
            let off = ((c[0] / W as f32 - 0.5) * W as f32 / H as f32).hypot(c[1] / H as f32 - 0.5);
            if off > 0.2 {
                add(off * 3., "off centre", x.t, x.t, format!("the subject sits {:.0} % of the height beside the middle", off * 100.));
            }
            // Light on the subject.
            let mut light: Vec<f32> = on.iter().map(|&at| { let c = x.pic.light[at]; crate::raster::display(0.2126 * c.x + 0.7152 * c.y + 0.0722 * c.z) }).collect();
            light.sort_by(f32::total_cmp);
            let q = |p: f32| light[((light.len() - 1) as f32 * p) as usize];
            if q(0.5) < 0.2 {
                add(0.9, "dark", x.t, x.t, format!("half of the subject is darker than {:.0} %", q(0.5) * 100.));
            }
            if q(0.95) - q(0.05) < 0.3 {
                add(0.8, "flat", x.t, x.t, "light and dark differ too little".into());
            }
        }
        if s.once && x.t == end && moments.len() > 1 {
            break;
        }
    }

    // ---- neighbours that cannot be told apart
    let mut edge: HashMap<(u16, u16), (f32, u32)> = HashMap::new();
    for y in 0..H - 1 {
        for x in 0..W - 1 {
            let at = y * W + x;
            for to in [at + 1, at + W] {
                let (a, b) = (still.pic.id[at], still.pic.id[to]);
                if a != b && a != NONE && b != NONE && m.scene.parts[a as usize].material != m.scene.parts[b as usize].material {
                    let e = edge.entry((a.min(b), a.max(b))).or_default();
                    e.0 += (lab(still.pic.light[at]) - lab(still.pic.light[to])).len();
                    e.1 += 1;
                }
            }
        }
    }
    for ((a, b), (d, n)) in edge {
        if n > 16 && d / (n as f32) < 7. {
            add(0.4 + n as f32 / 120., "alike", still.t, still.t, format!("{} and {} run into each other (colour difference {:.0})", name(a as usize), name(b as usize), d / n as f32));
        }
    }

    // ---- size of triangles and of surface detail on a full screen
    for i in 0..m.shapes.len() {
        if share(still, i) < 0.01 {
            continue;
        }
        let shape = &m.shapes[i];
        let world = placed(shape, &still.frame);
        let scale = SCREEN / H as f32;
        let (mut rough, mut total) = (0f32, 0f32);
        for t in &shape.f {
            let p = t.map(|k| still.pic.lens.see(world[k as usize]));
            let q = p[0];
            if q.x < 0. || q.y < 0. || q.x >= W as f32 || q.y >= H as f32 || still.pic.id[q.y as usize * W + q.x as usize] != i as u16 || q.z > still.pic.depth[q.y as usize * W + q.x as usize] + 3. {
                continue;
            }
            let long = (0..3).map(|k| { let (a, b) = (p[k], p[(k + 1) % 3]); (a.x - b.x).hypot(a.y - b.y) }).fold(0., f32::max) * scale;
            let bend = (0..3).map(|k| shape.v[t[k] as usize].normal.dot(shape.v[t[(k + 1) % 3] as usize].normal)).fold(1f32, f32::min).clamp(-1., 1.).acos().to_degrees();
            let area = ((p[1].x - p[0].x) * (p[2].y - p[0].y) - (p[1].y - p[0].y) * (p[2].x - p[0].x)).abs();
            total += area;
            // The error of a bent edge of this length, in pixels.
            if long * (bend.to_radians() * 0.125) > 2.2 && bend < 70. {
                rough += area;
            }
        }
        if total > 0. && rough / total > 0.06 {
            add(0.4 + rough / total * 2., "facets", still.t, still.t, format!("{}: {:.0} % of the visible surface shows corners at full size", name(i), rough / total * 100.));
        }
    }
    out.sort_by(|a, b| b.weight.total_cmp(&a.weight));
    // The same flaw in many parts of one kind is one flaw.
    let mut seen: HashMap<(&str, String), usize> = HashMap::new();
    out.retain(|f| {
        let n = seen.entry((f.rule, f.text.split(|c: char| c == ' ' || c == ':').next().unwrap_or("").to_string())).or_default();
        *n += 1;
        *n <= 3
    });
    out
}
