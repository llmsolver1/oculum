//! Vessels and nerves as curves (`oculum-tube`): made from the originals, measured against them
//! and against the meshes of today, with pictures of both.
use crate::{
    atlas::{self, Kind},
    blend::{Blend, Result},
    bp3d::Archive,
    bvh::Bvh,
    curve::Point,
    geom::*,
    hra::Atlas,
    pack::{self, Sources, gzip, vertex},
    recipe::Library,
    render, survey,
};
use oculum_tube::{End, Knot, Limits, Line, Store, Tree, View, Wall, codec, fit, make};
use rayon::prelude::*;
use std::{fs, path::Path, time::Instant};

const AORTA: [&str; 4] = ["Ascending aorta", "Aortic arch", "Thoracic aorta", "Abdominal aorta"];
const ROWS: f64 = 1800.0;

struct Source {
    part: u32,
    layer: usize,
    points: Vec<Point>,
}

fn wide(p: [f32; 3]) -> V3 {
    p.map(f64::from)
}
/// Distance of a point from a line of points, and the radius there.
fn from_line(p: V3, line: &[(V3, f64)]) -> (f64, f64) {
    let mut best = (f64::INFINITY, 0.0);
    for w in line.windows(2) {
        let axis = sub(w[1].0, w[0].0);
        let t = (dot(sub(p, w[0].0), axis) / dot(axis, axis).max(1e-30)).clamp(0.0, 1.0);
        let d = dist(p, mad(w[0].0, axis, t));
        if d < best.0 {
            best = (d, w[0].1 + (w[1].1 - w[0].1) * t);
        }
    }
    best
}
/// Points on the side of a round line.
fn surface(line: &[(V3, f64)], most: usize) -> Vec<V3> {
    let step = (line.len() / most).max(1);
    let mut out = vec![];
    for i in (1..line.len().saturating_sub(1)).step_by(step) {
        let (p, r) = line[i];
        let axis = unit(sub(line[i + 1].0, line[i - 1].0));
        let k = (0..3).min_by(|&a, &b| axis[a].abs().total_cmp(&axis[b].abs())).unwrap();
        let mut e = [0.0; 3];
        e[k] = 1.0;
        let u = unit(cross(axis, e));
        let v = cross(axis, u);
        for s in 0..32 {
            let (s, c) = (f64::from(s) / 32.0 * std::f64::consts::TAU).sin_cos();
            out.push(mad(p, add(mul(u, c), mul(v, s)), r));
        }
    }
    out
}
fn share(v: &mut [f64], at: f64) -> f64 {
    v.sort_by(f64::total_cmp);
    v.get(((v.len() as f64 * at) as usize).min(v.len().saturating_sub(1))).copied().unwrap_or(0.0)
}
fn dense(l: &Line, n: usize) -> Vec<(V3, f64)> {
    l.sample(n).iter().map(|p| (wide(p.at), f64::from(p.radius))).collect()
}

fn wall_of(layer: usize) -> Wall {
    match layer {
        3 => Wall::Artery,
        4 => Wall::Vein,
        _ => Wall::Solid,
    }
}

struct Shot {
    name: &'static str,
    centre: V3,
    half: f64,
    parts: Vec<u32>,
}

pub fn run(from: &Sources, table: &Path, web: &Path, out: &Path) -> Result<()> {
    fs::create_dir_all(out)?;
    let file = Blend::open(from.blend)?;
    let objects = atlas::objects(&file);
    let archive = Archive::open(from.bp3d)?;
    let rows = pack::table(table)?;
    let recipes = rows.iter().map(|r| (r.id.clone(), r.source.clone())).collect();
    let library = Library::new(&objects, &archive, Atlas::open(from.hra)?, recipes)?;
    let curves: std::collections::BTreeSet<&str> = objects.iter().filter(|o| o.kind == Kind::Curve).map(|o| o.name.as_str()).collect();
    let is_curve = |source: &str| {
        let first = source.split("; ").next().unwrap_or_default();
        source.starts_with("tube ") || first.strip_prefix("object ").is_some_and(|n| n.split(" + ").all(|n| curves.contains(n)))
    };
    let made: Vec<(usize, Vec<_>)> = rows
        .par_iter()
        .enumerate()
        .filter(|(_, r)| is_curve(&r.source))
        .map(|(i, r)| Ok::<_, String>((i, library.make(&r.source).map_err(|e| format!("{}: {e}", r.id))?.lines)))
        .collect::<std::result::Result<_, _>>()?;
    let mut sources: Vec<Source> = vec![];
    for (i, lines) in &made {
        for l in lines {
            let mut points = l.points.clone();
            if l.cyclic {
                points.extend(l.points.first());
            }
            sources.push(Source { part: *i as u32 + 1, layer: rows[*i].layer, points });
        }
    }
    sources.sort_by_key(|s| s.part);
    let lines: Vec<Option<Line>> = sources
        .par_iter()
        .map(|s| {
            let knots: Vec<Knot> = s.points.iter().map(|p| Knot { at: p.at.map(|x| x as f32), radius: p.radius as f32 }).collect();
            fit(s.part, &knots, Limits::default())
        })
        .collect();
    let (sources, lines): (Vec<Source>, Vec<Line>) = sources.into_iter().zip(lines).filter_map(|(s, l)| Some((s, l?))).unzip();
    for (s, l) in sources.iter().zip(&lines) {
        let thin = s.points.iter().map(|p| p.radius).fold(f64::INFINITY, f64::min);
        if thin < 0.0 || codec::unpack(&codec::pack(std::slice::from_ref(l))).is_none() {
            println!("{}: least radius {:.3} mm, {} knots, first {:?}", rows[s.part as usize - 1].name, thin * 1000.0, l.knots.len(), l.knots[0]);
        }
    }
    let packed = codec::pack(&lines);
    fs::write(out.join("tubes.bin"), gzip(&packed)?)?;
    let lines = codec::unpack(&packed).ok_or("the packed lines do not come back")?;

    println!("== lines by layer: parts, lines, points of the source, knots, bytes packed");
    let mut layers: Vec<usize> = sources.iter().map(|s| s.layer).collect();
    layers.sort_unstable();
    layers.dedup();
    for layer in &layers {
        let own: Vec<usize> = (0..lines.len()).filter(|&i| sources[i].layer == *layer).collect();
        let some: Vec<Line> = own.iter().map(|&i| lines[i].clone()).collect();
        let mut parts: Vec<u32> = some.iter().map(|l| l.part).collect();
        parts.dedup();
        println!(
            "layer {layer}: {} {} {} {} {}",
            parts.len(),
            own.len(),
            own.iter().map(|&i| sources[i].points.len()).sum::<usize>(),
            some.iter().map(|l| l.knots.len()).sum::<usize>(),
            gzip(&codec::pack(&some))?.len()
        );
    }
    println!("all: {} bytes, {} packed", packed.len(), gzip(&packed)?.len());

    println!("== against the source (mm)");
    let off: Vec<(f64, f64, f64, f64)> = sources
        .par_iter()
        .zip(&lines)
        .map(|(s, l)| {
            let source: Vec<(V3, f64)> = s.points.iter().map(|p| (p.at, p.radius)).collect();
            let ours = dense(l, 24);
            let (mut far, mut thick) = (0.0f64, 0.0f64);
            for (a, b) in [(&ours, &source), (&source, &ours)] {
                for (p, r) in a {
                    let (d, q) = from_line(*p, b);
                    far = far.max(d);
                    thick = thick.max((r - q).abs() - q * 0.05);
                }
            }
            let kink = |line: &[(V3, f64)]| {
                let ways: Vec<V3> = line.windows(2).filter(|w| dist(w[0].0, w[1].0) > 1e-7).map(|w| unit(sub(w[1].0, w[0].0))).collect();
                ways.windows(2).map(|w| dot(w[0], w[1]).clamp(-1.0, 1.0).acos().to_degrees()).fold(0.0, f64::max)
            };
            let knot = l.pieces().windows(2).map(|w| dot(wide(w[0].place(1.0).along), wide(w[1].place(0.0).along)).clamp(-1.0, 1.0).acos().to_degrees()).fold(0.0, f64::max);
            (far, thick, kink(&source), knot)
        })
        .collect();
    let mut far: Vec<f64> = off.iter().map(|o| o.0 * 1000.0).collect();
    let mut kinks: Vec<f64> = off.iter().map(|o| o.2).collect();
    println!("line: half {:.3}, 99 % {:.3}, largest {:.3}", share(&mut far.clone(), 0.5), share(&mut far.clone(), 0.99), share(&mut far, 1.0));
    println!("radius, beyond 5 %: largest {:.3} mm", off.iter().map(|o| o.1).fold(0.0, f64::max) * 1000.0);
    println!("sharpest turn of a source line: half {:.0}, 90 % {:.0}, largest {:.0} degrees; at our knots {:.3}", share(&mut kinks.clone(), 0.5), share(&mut kinks.clone(), 0.9), share(&mut kinks, 1.0), off.iter().map(|o| o.3).fold(0.0, f64::max));
    let mut worst: Vec<usize> = (0..off.len()).collect();
    worst.sort_by(|a, b| off[*b].0.total_cmp(&off[*a].0));
    for &i in worst.iter().take(6) {
        println!("  {:.3} mm, radius {:.3} {}", off[i].0 * 1000.0, off[i].1 * 1000.0, rows[lines[i].part as usize - 1].name);
    }

    let layer_of = |part: u32| rows[part as usize - 1].layer;
    let start = Instant::now();
    let tree = Tree::new(lines.clone(), |a, b| layer_of(a) == layer_of(b));
    println!("== ends ({} ms)", start.elapsed().as_millis());
    for layer in &layers {
        let ends: Vec<End> = (0..tree.lines.len()).filter(|&i| sources[i].layer == *layer).flat_map(|i| tree.ends[i]).collect();
        let n = |f: fn(&End) -> bool| ends.iter().filter(|e| f(e)).count();
        println!(
            "layer {layer}: branch {}, follows {}, short {} (over 0.1 mm {}), free {}",
            n(|e| matches!(e, End::Branch(_))),
            n(|e| matches!(e, End::Follows(_))),
            n(|e| matches!(e, End::Short(..))),
            n(|e| matches!(e, End::Short(_, d) if *d > 0.000_1)),
            n(|e| *e == End::Free)
        );
    }

    // The meshes of today, by the id of the part.
    let today = survey::parts(web, false)?;
    let mesh_of = |part: u32| today.iter().find(|i| i.part.id == rows[part as usize - 1].id);
    let bytes = |parts: &[u32]| -> Result<usize> {
        let (mut v, mut t, mut base) = (vec![], vec![], 0u32);
        for i in parts.iter().filter_map(|&p| mesh_of(p)) {
            for (p, n) in i.geometry.pos.iter().zip(&i.geometry.normal) {
                vertex(*p, *n, 0.0, i.id, &mut v);
            }
            t.extend(i.geometry.tris.iter().flatten().flat_map(|x| (x + base).to_le_bytes()));
            base += i.geometry.pos.len() as u32;
        }
        v.extend(t);
        Ok(gzip(&v)?.len())
    };
    let aorta: Vec<u32> = (1..=rows.len() as u32).filter(|&p| layer_of(p) == 3 && AORTA.contains(&rows[p as usize - 1].name.as_str())).collect();
    let mut trunk = aorta.clone();
    for (l, ends) in tree.lines.iter().zip(&tree.ends) {
        for e in ends {
            if let End::Branch(j) | End::Follows(j) | End::Short(j, _) = e {
                let other = tree.lines[*j as usize].part;
                if aorta.contains(&other) {
                    trunk.push(l.part);
                }
                if aorta.contains(&l.part) {
                    trunk.push(other);
                }
            }
        }
    }
    trunk.sort_unstable();
    trunk.dedup();
    let hand: Vec<u32> = today
        .iter()
        .filter(|i| i.layer == 3 && i.part.region.as_deref() == Some("hand") && i.part.bounds[0][0] > 0.0)
        .filter_map(|i| rows.iter().position(|r| r.id == i.part.id))
        .map(|i| i as u32 + 1)
        .collect();
    let vessels: Vec<u32> = (1..=rows.len() as u32).filter(|&p| matches!(layer_of(p), 3 | 4) && rows[p as usize - 1].id.starts_with("ZA-") && !rows[p as usize - 1].id.starts_with("ZA-X")).collect();
    let centre = |parts: &[u32]| {
        let all: Vec<V3> = tree.lines.iter().filter(|l| parts.contains(&l.part)).flat_map(|l| l.knots.iter().map(|k| wide(k.at))).collect();
        Bounds::of(&all).centre()
    };
    let (body, palm) = ([0.0, 0.88, 0.0], centre(&hand));
    // The arch with the vessels of head and arms; the point where the mesenteric artery leaves.
    let arch = [0.012, 1.375, 0.01];
    let shots = [
        Shot { name: "vessels-body", centre: body, half: 1.02, parts: vessels.clone() },
        Shot { name: "vessels-chest", centre: [0.0, 1.3, 0.0], half: 0.3, parts: vessels.clone() },
        Shot { name: "vessels-neck", centre: [0.0, 1.465, 0.0], half: 0.145, parts: vessels.clone() },
        Shot { name: "vessels-hand", centre: palm, half: 0.11, parts: vessels.clone() },
        Shot { name: "aorta-all", centre: centre(&aorta), half: 0.3, parts: trunk.clone() },
        Shot { name: "aorta-arch", centre: arch, half: 0.05, parts: trunk.clone() },
        Shot { name: "aorta-near", centre: arch, half: 0.02, parts: trunk.clone() },
        Shot { name: "hand-all", centre: palm, half: 0.14, parts: hand.clone() },
        Shot { name: "hand-palm", centre: palm, half: 0.05, parts: hand.clone() },
        Shot { name: "hand-near", centre: palm, half: 0.02, parts: hand.clone() },
    ];
    println!("== bytes packed: curves against meshes of today");
    for (name, parts) in [("aorta and branches", &trunk), ("hand", &hand), ("arteries and veins", &vessels)] {
        let some: Vec<Line> = tree.lines.iter().filter(|l| parts.contains(&l.part)).cloned().collect();
        println!("{name}: {} parts, {} against {}", parts.len(), gzip(&codec::pack(&some))?.len(), bytes(parts)?);
    }
    println!("== views (1800 rows): triangles in view today, ours in view / made, ms; outline px against the source, half / 99 % / largest, today and ours");
    let wall = |part: u32| wall_of(layer_of(part));
    let store = || {
        let layers: Vec<usize> = rows.iter().map(|r| r.layer).collect();
        Store::new(tree.clone(), move |part| wall_of(layers[part as usize - 1]))
    };
    for shot in &shots {
        let scale = ROWS / 2.0 / shot.half;
        let inside = |lo: V3, hi: V3| {
            let reach = [shot.half * 1.6, shot.half];
            (0..2).all(|k| hi[k] > shot.centre[k] - reach[k] && lo[k] < shot.centre[k] + reach[k])
        };
        let zoom = oculum_tube::level(scale as f32);
        // From afar thin vessels keep more of it than they use.
        let view = View { error: if scale < 1500.0 { 0.5 } else { 0.32 }, open: false };
        let shown = |p: u32| shot.parts.binary_search(&p).is_ok();
        let seen_box = |b: [[f32; 3]; 2]| inside(wide(b[0]), wide(b[1]));
        // From nothing, then the same view again, then nearer by a fifth from there.
        let (mut times, mut again, mut nearer) = (vec![], vec![], vec![]);
        for _ in 0..5 {
            let mut store = store();
            for (list, zoom) in [(&mut times, zoom), (&mut again, zoom), (&mut nearer, zoom * 1.2)] {
                let start = Instant::now();
                store.draw(view, zoom, shown, seen_box);
                list.push(start.elapsed().as_secs_f64() * 1000.0);
            }
        }
        let mut store = store();
        let drawn = store.draw(view, zoom, shown, seen_box);
        let mut mesh = oculum_tube::Mesh::default();
        for d in &drawn.draws {
            let base = mesh.pos.len() as u32;
            mesh.pos.extend(&d.mesh.pos);
            mesh.normal.extend(&d.mesh.normal);
            mesh.tris.extend(d.mesh.tris.iter().map(|t| t.map(|i| i + base)));
            mesh.parts.push((d.part, mesh.tris.len() as u32));
        }
        let pos: Vec<V3> = mesh.pos.iter().map(|p| wide(*p)).collect();
        let seen = |pos: &[V3], tris: &[[u32; 3]]| {
            tris.iter().filter(|t| { let b = Bounds::of(&t.map(|i| pos[i as usize])); inside(b.lo, b.hi) }).count()
        };
        let items: Vec<_> = shot.parts.iter().filter_map(|&p| mesh_of(p)).collect();
        let theirs: usize = items.iter().map(|i| seen(&i.geometry.pos, &i.geometry.tris)).sum();
        // Each line alone, so that the soft edges of its mouths do not count as errors.
        let errors: Vec<[Vec<f64>; 2]> = (0..tree.lines.len())
            .into_par_iter()
            .filter(|&i| shown(tree.lines[i].part))
            .map(|i| {
                let line = &tree.lines[i];
                let alone = Tree::new(vec![line.clone()], |_, _| false);
                let m = make(&alone, view, zoom, |_| true, wall);
                let ours = Bvh::new(&m.pos.iter().map(|p| wide(*p)).collect::<Vec<_>>(), &m.tris);
                let source: Vec<(V3, f64)> = sources[i].points.iter().map(|p| (p.at, p.radius)).collect();
                let far = |points: Vec<V3>, tree: &Bvh| -> Vec<f64> {
                    let here = |p: &V3| (0..2).all(|k| (p[k] - shot.centre[k]).abs() < shot.half * [1.6, 1.0][k]);
                    points.iter().filter(|p| here(p)).map(|p| tree.closest(*p, 1.0).map_or(1.0, |h| h.distance) * scale).collect()
                };
                let old = mesh_of(line.part).map(|t| far(surface(&source, 120), &Bvh::new(&t.geometry.pos, &t.geometry.tris)));
                [old.unwrap_or_default(), far(surface(&dense(line, 16), 120), &ours)]
            })
            .collect();
        let mut all = [vec![], vec![]];
        for e in errors {
            for (all, e) in all.iter_mut().zip(e) {
                all.extend(e);
            }
        }
        let line = |v: &mut Vec<f64>| format!("{:.2} / {:.2} / {:.2}", share(v, 0.5), share(v, 0.99), share(v, 1.0));
        let [a, b] = &mut all;
        println!(
            "{}\t{:.1} px/mm\t{theirs}\t{} / {}\t{:.1} ms, again {:.2}, nearer {:.1}\t{}\t{}",
            shot.name,
            scale / 1000.0,
            seen(&pos, &mesh.tris),
            mesh.tris.len(),
            share(&mut times, 0.5),
            share(&mut again, 0.5),
            share(&mut nearer, 0.5),
            line(a),
            line(b)
        );
        let colour = |layer: usize| if layer == 4 { [0.34, 0.45, 0.72] } else { [0.78, 0.24, 0.19] };
        let old: Vec<render::Solid> = items
            .iter()
            .map(|i| render::Solid { pos: i.geometry.pos.clone(), normal: i.geometry.normal.clone(), tris: i.geometry.tris.clone(), colour: colour(i.layer) })
            .collect();
        // One solid for each colour.
        let mut kinds: std::collections::BTreeMap<usize, Vec<[u32; 3]>> = Default::default();
        let mut first = 0;
        for &(part, end) in &mesh.parts {
            kinds.entry(layer_of(part)).or_default().extend(&mesh.tris[std::mem::replace(&mut first, end as usize)..end as usize]);
        }
        let normal: Vec<V3> = mesh.normal.iter().map(|n| wide(*n)).collect();
        let new: Vec<render::Solid> =
            kinds.into_iter().map(|(layer, tris)| render::Solid { pos: pos.clone(), normal: normal.clone(), tris, colour: colour(layer) }).collect();
        let cam = render::Camera { centre: shot.centre, half: shot.half, yaw: 0.0, pitch: 0.0, size: [900, 900] };
        let coarse = read_survey(web, &shot.parts.iter().filter_map(|&p| mesh_of(p).map(|i| (i.id, colour(i.layer)))).collect())?;
        let three: Vec<Vec<u8>> = [&coarse, &old, &new].map(|s| render::draw(s, &cam)).into();
        let row = 900 * 3;
        let rgb: Vec<u8> = (0..900).flat_map(|y| three.iter().flat_map(move |p| p[y * row..(y + 1) * row].iter().copied())).collect();
        render::png(&out.join(format!("{}.png", shot.name)), [2700, 900], &rgb)?;
    }
    Ok(())
}

/// The overview models that the app shows while something moves.
fn read_survey(web: &Path, wanted: &HashMap<u32, V3>) -> Result<Vec<render::Solid>> {
    let mut out = vec![];
    for name in ["home", "systems"] {
        for (id, g) in survey::read(&web.join(format!("anatomy/survey-{name}.mesh")))? {
            if let Some(colour) = wanted.get(&id) {
                out.push(render::Solid { pos: g.pos, normal: g.normal, tris: g.tris, colour: *colour });
            }
        }
    }
    Ok(out)
}
