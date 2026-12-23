//! Builds the mesh scenes. `cargo run -p oculum-bake -- help`
mod cache;
mod emit;
mod field;
mod heart;
mod image;
mod import;
mod knee;
mod nrrd;
mod solid;
mod surface;
mod view;

use oculum_scene::math::{V3, v3};
use std::fs;

fn colour(label: i16) -> Option<[u8; 3]> {
    Some(match label {
        0 => return None,
        9 => [225, 200, 90],
        12..=30 => [200, 70, 70],
        31..=49 => [235, 235, 225],
        61..=69 => [250, 230, 30],
        71 | 73..=75 => [255, 40, 30],
        72 | 77 | 78 => [50, 110, 255],
        81 | 82 => [80, 230, 230],
        83..=86 => [150, 150, 255],
        95..=98 => [225, 190, 140],
        _ => [255, 0, 255],
    })
}

fn heart(body: &str, out: &str, only: Option<&str>) {
    let h = heart::parts::Heart::build(body);
    let cycle = oculum_physiology::CardiacCycle::RESTING;
    let rig = std::sync::Arc::new(heart::rig::Rig::build(&h, &cycle));
    let (joints, script) = heart::steps::script(&h, &rig, &cycle);
    write(["heart", "heart", "beat"], joints, h.recipes(&rig), vec![], &script, out, only);
}

/// Slices through every closed solid of the heart, to see how they fit.
fn heart_slices(body: &str, out: &str) {
    let s = heart::source::Source::new(body);
    let parts: [(&str, [u8; 3]); 22] = [
        ("wall-of-ventricle", [150, 60, 70]), ("wall-of-left-atrium", [190, 110, 90]), ("wall-of-right-atrium", [110, 90, 150]),
        ("cavity-of-left-ventricle", [255, 60, 50]), ("cavity-of-right-ventricle", [60, 90, 220]),
        ("cavity-of-left-atrium", [255, 130, 110]), ("cavity-of-right-atrium", [110, 150, 255]),
        ("anterior-leaflet-of-mitral-valve", [255, 255, 160]), ("posterior-leaflet-of-mitral-valve", [230, 230, 90]),
        ("anterior-leaflet-of-tricuspid-valve", [200, 255, 200]), ("posterior-leaflet-of-tricuspid-valve", [120, 230, 120]), ("septal-leaflet-of-tricuspid-valve", [60, 200, 90]),
        ("lateral-papillary-muscle-of-left-ventricle", [255, 150, 0]), ("region-of-papillary-muscle-of-left-ventricle", [255, 190, 60]),
        ("anterior-papillary-muscle-of-right-ventricle", [255, 120, 200]), ("posterior-papillary-muscle-of-right-ventricle", [230, 60, 180]), ("septal-papillary-muscle-of-right-ventricle", [200, 100, 220]),
        ("anterior-cusp-of-aortic-valve", [255, 255, 255]), ("ascending-aorta", [255, 170, 170]), ("pulmonary-trunk", [150, 200, 255]), ("superior-vena-cava", [90, 90, 160]), ("inferior-vena-cava", [90, 90, 160]),
    ];
    let fields: Vec<_> = parts.iter().map(|(k, c)| (s.field(k, 0.8, 0.), *c)).collect();
    let (n, step) = (330usize, 0.5f32);
    let mut img = image::Rgb::new(n * 5, n * 2);
    for i in 0..10 {
        let k = i as f32 - 4.5;
        for y in 0..n {
            for x in 0..n {
                let (u, v) = ((x as f32 - n as f32 * 0.5) * step, (n as f32 * 0.5 - y as f32) * step);
                // Top row: from front to back. Bottom row: from left to right.
                let p = if i < 5 { v3(u, v, (2. - i as f32) * 16.) } else { v3((i as f32 - 7.) * 17., v, u) };
                let mut c = [12u8, 14, 18];
                for (f, col) in &fields {
                    let d = f.at(p);
                    if d < 0. {
                        c = if d > -0.6 { col.map(|v| v / 3) } else { *col };
                    }
                }
                img.set((i % 5) * n + x, i / 5 * n + y, c);
            }
        }
        let _ = k;
    }
    img.save(out);
}

/// Slices of the MRI with the labels drawn over the right half of each pair.
fn slices(dir: &str, out: &str) {
    let mri = nrrd::read(&fs::read(format!("{dir}/I.nrrd")).unwrap()).unwrap();
    let seg = nrrd::read(&fs::read(format!("{dir}/seg.nrrd")).unwrap()).unwrap();
    println!("mri {:?} {:?} {:?} {}", mri.size, mri.step, mri.origin, mri.space);
    println!("seg {:?} {:?} {:?} {}", seg.size, seg.step, seg.origin, seg.space);
    let at = |v: &nrrd::Volume, p: [f32; 3]| -> i16 {
        let i: [i64; 3] = std::array::from_fn(|a| ((p[a] - v.origin[a]) / v.step[a][a]).round() as i64);
        if (0..3).any(|a| i[a] < 0 || i[a] >= v.size[a] as i64) {
            return 0;
        }
        v.data[i[0] as usize + v.size[0] * (i[1] as usize + v.size[1] * i[2] as usize)]
    };
    // LPS millimetres: axial at six heights, sagittal and coronal at six positions each.
    let s = 280;
    let mm = |i: usize| (i as f32 + 0.5) * 0.5 - 70.;
    let mut img = image::Rgb::new(s * 6, s * 6);
    for (col, c) in [-50f32, -30., -14., 0., 20., 45.].into_iter().enumerate() {
        for y in 0..s {
            for x in 0..s {
                let views = [[mm(x), mm(y), c], [c * 0.7, mm(x), -mm(y)], [mm(x), c * 0.6, -mm(y)]];
                for (row, p) in views.into_iter().enumerate() {
                    let g = (f32::from(at(&mri, p)) / 5.).clamp(0., 255.) as u8;
                    img.set(col * s + x, row * 2 * s + y, [g, g, g]);
                    let l = colour(at(&seg, p)).map_or([g, g, g], |c| c.map(|c| (c as f32 * 0.75 + g as f32 * 0.25) as u8));
                    img.set(col * s + x, (row * 2 + 1) * s + y, l);
                }
            }
        }
    }
    img.save(out);
}

/// MRI slices in scene axes with a 10 mm ruler: axial `y:..`, sagittal `x:..`, coronal `z:..`.
fn zoom(scan: &str, out: &str, cuts: &[&str]) {
    let a = knee::atlas::Atlas::open(scan);
    let s = 560;
    let pics: Vec<_> = cuts.iter().map(|c| {
        let (axis, v) = c.split_once(':').expect("axis:value");
        let v: f32 = v.parse().unwrap();
        let mut img = image::Rgb::new(s, s);
        for y in 0..s {
            for x in 0..s {
                let (h, t) = ((x as f32 / s as f32 - 0.5) * 140., (0.5 - y as f32 / s as f32) * 140.);
                let p = match axis { "y" => v3(h, v, t), "x" => v3(v, t, h), _ => v3(h, t, v) };
                let g = (a.mri_at(p) / 3.2).clamp(0., 255.) as u8;
                let tick = |q: f32| (q / 10. - (q / 10.).round()).abs() < 0.012;
                let zero = h.abs() < 0.2 || t.abs() < 0.2;
                img.set(x, y, if zero { [90, 200, 90] } else if tick(h) || tick(t) { [g / 2 + 30, g / 2 + 30, g / 2 + 60] } else { [g, g, g] });
            }
        }
        img
    }).collect();
    view::sheet(&pics, 3).save(out);
}

/// The anatomy, layer by layer.
fn look(scan: &str, body: &str, out: &str) {
    let a = knee::atlas::Atlas::open(scan);
    let b = knee::bones::Bones::build(&a, body);
    let t = knee::tissue::Tissue::build(&a, &b);
    let mesh = |s: &solid::Solid, h: f32| s.mesh(h, 0.1);
    let mut layers: Vec<(usize, surface::Mesh, [f32; 3])> = vec![];
    for s in [&b.femur, &b.tibia, &b.fibula, &b.patella] {
        layers.push((0, mesh(s, 1.), [0.78, 0.66, 0.48]));
    }
    for c in t.cartilage.values() {
        layers.push((0, mesh(&c.solid, 0.7), [0.72, 0.78, 0.86]));
    }
    for (k, s) in &t.solids {
        let (l, c) = match *k {
            k if k.starts_with("meniscus") => (0, [0.35, 0.62, 0.62]),
            "fat-pad" => (2, [0.85, 0.68, 0.25]),
            "extensor" => (1, [0.88, 0.85, 0.75]),
            k if k.contains("tendon") || k.contains("tract") => (1, [0.85, 0.82, 0.72]),
            "saphenous-vein" => (1, [0.15, 0.2, 0.5]),
            _ => (2, [0.5, 0.12, 0.1]),
        };
        layers.push((l, mesh(s, 1.), c));
    }
    for (k, s) in &t.bands {
        if matches!(*k, "quadriceps-tendon" | "patellar-tendon") {
            continue;
        }
        let c = match *k {
            k if k.contains("artery") => [0.65, 0.08, 0.06],
            k if k.contains("vein") => [0.15, 0.2, 0.5],
            k if k.contains("nerve") => [0.85, 0.75, 0.2],
            _ => [0.88, 0.85, 0.75],
        };
        let f: solid::Solid = s.field(0.6).into();
        layers.push((usize::from(!matches!(*k, "acl" | "pcl" | "lcl" | "mcl")), mesh(&f, 0.6), c));
    }
    layers.push((3, mesh(&t.deep, 1.4), [0.75, 0.6, 0.55]));
    layers.push((4, mesh(&t.skin, 1.6), [0.72, 0.5, 0.4]));
    let bad: Vec<_> = layers.iter().filter(|l| l.1.open_edges() > 0).map(|l| (l.0, l.1.open_edges())).collect();
    println!("{} surfaces, {} triangles, open: {bad:?}", layers.len(), layers.iter().map(|l| l.1.f.len()).sum::<usize>());
    let mut pics = vec![];
    for (lo, hi) in [(0, 0), (0, 2), (4, 4)] {
        let items: Vec<_> = layers.iter().filter(|l| l.0 >= lo && l.0 <= hi).map(|(_, m, c)| view::Item::new(m, *c)).collect();
        for d in [V3::Z, v3(0.9, 0.2, 0.7), v3(-0.9, 0.2, 0.7), -V3::Z] {
            pics.push(view::picture(&items, d, V3::Y, V3::ZERO, if hi == 0 { 130. } else { 262. }, 460, 560));
        }
    }
    view::sheet(&pics, 4).save(out);
}

/// Prints the measurements of the plan.
fn plan(scan: &str, body: &str) {
    let a = knee::atlas::Atlas::open(scan);
    let b = knee::bones::Bones::build(&a, body);
    let t = knee::tissue::Tissue::build(&a, &b);
    let p = knee::plan::Plan::new(&b, &t, body);
    for (k, v) in &p.notes {
        println!("{k:40} {v:7.1}");
    }
    println!("hip {:?} knee {:?} ankle {:?}", p.hip, p.knee, p.ankle);
    println!("femur frame {:?}\ntibia frame {:?}\npatella frame {:?}", p.femur, p.tibia, p.patella);
    println!("flexion {:?}\nepicondyles {:?}", p.flexion, p.epicondyles);
}

/// Implants alone and seated on the cut bones.
fn implants(scan: &str, body: &str, out: &str) {
    use oculum_scene::math::Rigid;
    let a = knee::atlas::Atlas::open(scan);
    let b = knee::bones::Bones::build(&a, body);
    let t = knee::tissue::Tissue::build(&a, &b);
    let p = knee::plan::Plan::new(&b, &t, body);
    let i = knee::implants::Implants::build(&p, &b.tibia);
    let femur = [p.distal_femur, p.anterior_femur, p.posterior_femur, p.anterior_chamfer, p.posterior_chamfer].into_iter().fold(b.femur.clone(), solid::Solid::cut).minus(&i.box_cut).within(field::Bounds::new(v3(-90., -60., -90.), v3(90., 80., 90.)));
    let tibia = b.tibia.clone().cut(p.tibial).minus(&i.keel_hole).within(field::Bounds::new(v3(-90., -90., -90.), v3(90., 0., 90.)));
    let patella = b.patella.clone().cut(p.patellar).minus(&i.peg_holes);
    let (steel, poly, cement, bone) = ([0.62, 0.64, 0.68], [0.9, 0.9, 0.88], [0.55, 0.6, 0.5], [0.78, 0.66, 0.48]);
    let mesh = |s: &solid::Solid| { let m = s.mesh(0.42, 0.02); println!("{:6} triangles, open {}, {:.1} cm3", m.f.len(), m.open_edges(), m.volume() / 1000.); m };
    let f = [(mesh(&femur), bone), (mesh(&i.femoral), steel), (mesh(&i.cement_femur), cement)];
    let l = [(mesh(&tibia), bone), (mesh(&i.tray), steel), (mesh(&i.insert), poly), (mesh(&i.cement_tibia), cement), (mesh(&b.fibula), bone)];
    let k = [(mesh(&patella), bone), (mesh(&i.button), poly), (mesh(&i.cement_patella), cement)];
    let show = |set: &[&(surface::Mesh, [f32; 3])], d: V3, at: V3, mm: f32| {
        let items: Vec<_> = set.iter().map(|(m, c)| view::Item::new(m, *c)).collect();
        view::picture(&items, d, if d.y.abs() > 0.9 { V3::Z } else { V3::Y }, at, mm, 460, 460)
    };
    // The leg brought to full extension under the femoral component.
    let seat = Rigid { p: p.femur.world(v3(0., -i.gap, i.contact_z[0] - i.contact_z[1])), ..p.femur.rigid() }.then_inner(p.tibia.rigid().inverse());
    let moved: Vec<(surface::Mesh, [f32; 3])> = l.iter().map(|(m, c)| (surface::Mesh { v: m.v.iter().map(|&v| seat.apply(v)).collect(), f: m.f.clone() }, *c)).collect();
    let (fo, to) = (p.femur.o, p.tibia.o);
    let all: Vec<_> = f.iter().chain(&moved).collect();
    let pics = vec![
        show(&[&f[1]], v3(0.35, -0.25, 1.), fo, 90.), show(&[&f[1]], v3(0.5, 0.5, -1.), fo, 90.), show(&[&f[0]], v3(0.4, -0.7, 0.7), fo, 100.), show(&[&f[0], &f[1], &f[2]], V3::X, fo, 100.),
        show(&[&l[1]], v3(0.5, 0.6, 0.8), to, 100.), show(&[&l[2]], v3(0.4, 0.8, 0.7), to, 100.), show(&[&l[0], &l[1]], V3::Y, to, 100.), show(&[&k[0], &k[1], &k[2]], v3(0.9, 0.3, -0.3), p.patella.o, 60.),
        show(&all, V3::Z, fo, 150.), show(&all, V3::X, fo, 150.), show(&all, v3(-0.7, 0.2, 0.7), fo, 150.), show(&all, -V3::Z, fo, 150.),
    ];
    view::sheet(&pics, 4).save(out);
    // Clearance between metal and polyethylene in extension, sampled on the insert.
    let mut close = f32::MAX;
    let mut deep = 0;
    for v in &moved[2].0.v {
        let d = i.femoral.at(*v);
        close = close.min(d);
        if d < -0.3 { deep += 1; if deep % 40 == 1 { println!("  overlap {d:.2} at femoral {:?}", p.femur.local(*v)); } }
    }
    println!("cuts at z {:.1} and {:.1}; bone around the keel {:.1} mm", p.anterior, p.posterior, i.keel_cover);
    println!("closest metal to polyethylene {close:.2} mm; {deep} points deeper than 0.3 mm");
}

/// Materials of the scene: presets plus a few of its own.
fn materials() -> Vec<oculum_scene::Material> {
    use oculum_scene::presets;
    let like = |key: &str, from: &str, albedo: [f32; 3]| oculum_scene::Material { key: key.into(), albedo, ..presets::material(from).unwrap() };
    let mut all = presets::all();
    // Heart tissue, until the renderer has its own presets.
    for (key, from, albedo) in [
        ("myocardium", "muscle", [0.30, 0.055, 0.06]), ("epicardium", "muscle", [0.36, 0.10, 0.085]), ("endocardium", "capsule", [0.40, 0.13, 0.12]),
        ("valve-leaflet", "ligament", [0.78, 0.68, 0.55]), ("aorta-wall", "capsule", [0.72, 0.42, 0.38]), ("epicardial-fat", "fat", [0.72, 0.52, 0.2]),
        ("blood-venous", "artery", [0.12, 0.004, 0.012]), ("blood-arterial", "artery", [0.38, 0.006, 0.008]),
    ] {
        if presets::material(key).is_none() {
            all.push(like(key, from, albedo));
        }
    }
    all.push(like("great-vein", "aorta-wall", [0.47, 0.32, 0.38]));
    all.push(like("alveolus", "valve-leaflet", [0.70, 0.33, 0.30]));
    all.push(like("capillary", "valve-leaflet", [0.62, 0.25, 0.25]));
    all.push(like("oxygen", "polyethylene", [0.62, 0.85, 0.95]));
    all.push(like("carbon-dioxide", "polyethylene", [0.24, 0.26, 0.30]));
    all.push(like("suture", "instrument-black", [0.02, 0.03, 0.09]));
    all.push(like("suture-pale", "polyethylene", [0.42, 0.36, 0.62]));
    all.push(like("scar", "skin", [0.60, 0.22, 0.17]));
    all.push(like("ink", "instrument-black", [0.09, 0.03, 0.16]));
    all.push(like("trial-plastic", "glove-blue", [0.03, 0.17, 0.33]));
    all.push(like("tracker-ball", "instrument-black", [0.62, 0.63, 0.64]));
    all
}

/// Builds the knee and its script. With `only`, just the parts whose key contains it.
fn bake(scan: &str, body: &str, out: &str, only: Option<&str>) {
    let k = knee::parts::Knee::build(scan, body);
    let author = knee::steps::Author::new(&k);
    let recipes = k.recipes(body);
    let points = vec![("knee".into(), k.plan.knee), ("hip".into(), k.plan.hip), ("ankle".into(), k.plan.ankle), ("flexion-medial".into(), k.plan.flexion[0]), ("flexion-lateral".into(), k.plan.flexion[1])];
    write(["knee-replacement", "knee", "guide"], author.joints(), recipes, points, &author.script(), out, only);
}

/// Meshes the recipes and writes scene and script. `names`: key, scene file, script file.
fn write(names: [&str; 3], joints: Vec<oculum_scene::Joint>, recipes: Vec<emit::Recipe>, points: Vec<(String, V3)>, script: &oculum_scene::Script, out: &str, only: Option<&str>) {
    use rayon::prelude::*;
    let start = std::time::Instant::now();
    let mut scene = oculum_scene::Scene::new(names[0]);
    scene.materials = materials();
    scene.joints = joints;
    let recipes: Vec<_> = recipes.into_iter().filter(|r| only.is_none_or(|o| r.key.contains(o))).collect();
    let keys: Vec<String> = scene.materials.iter().map(|m| m.key.clone()).collect();
    let index = |m: &str| keys.iter().position(|n| n == m).unwrap_or_else(|| panic!("material {m}")) as u16;
    // Parts are meshed on their own, then joined in recipe order.
    let made: Vec<oculum_scene::Scene> = recipes.par_iter().map(|r| {
        let mut one = oculum_scene::Scene::new("part");
        let ok = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| emit::emit(&mut one, r, &index)));
        if ok.is_err() {
            println!("FAILED: {}", r.key);
            one = oculum_scene::Scene::new("part");
        }
        one
    }).collect();
    for one in &made {
        for p in &one.parts {
            let v: Vec<_> = (0..p.vertices).map(|i| one.vertex(p, i)).collect();
            let i = &one.indices[p.first_index as usize..(p.first_index + p.indices) as usize];
            scene.push(&p.key, p.material, &p.source, &v, i);
        }
    }
    scene.points = points;
    let bytes = scene.write();
    let check = oculum_scene::Scene::read(&bytes).expect("the written scene reads back");
    fs::create_dir_all(out).unwrap();
    fs::write(format!("{out}/{}.osc", names[1]), &bytes).unwrap();
    let mut zip = flate2::write::GzEncoder::new(vec![], flate2::Compression::best());
    std::io::Write::write_all(&mut zip, &bytes).unwrap();
    let zip = zip.finish().unwrap();
    fs::write(format!("{out}/{}.osc.gz", names[1]), &zip).unwrap();
    if only.is_none() {
        for p in script.problems(&check) {
            println!("script: {p}");
        }
    }
    fs::write(format!("{out}/{}.json", names[2]), script.write()).unwrap();
    let mut big: Vec<_> = scene.parts.iter().map(|p| (p.indices / 3, p.key.as_str())).collect();
    big.sort_unstable_by(|a, b| b.cmp(a));
    println!("{} parts, {} triangles, {:.1} MB, {:.1} MB packed, {:.0} s", scene.parts.len(), scene.indices.len() / 3, bytes.len() as f32 / 1e6, zip.len() as f32 / 1e6, start.elapsed().as_secs_f32());
    println!("largest: {:?}", &big[..big.len().min(14)]);
}

fn finish(r: knee::check::Report) {
    for l in &r.lines {
        println!("{l}");
    }
    println!("{} checks, {} failed", r.lines.len(), r.failed);
    std::process::exit(i32::from(r.failed > 0));
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["heart", body, out] => heart(body, out, None),
        ["heart", body, out, only] => heart(body, out, Some(only)),
        ["check-heart", body, out] => {
            let h = heart::parts::Heart::build(body);
            let rig = heart::rig::Rig::build(&h, &oculum_physiology::CardiacCycle::RESTING);
            let scene = oculum_scene::Scene::read(&fs::read(format!("{out}/heart.osc")).unwrap()).unwrap();
            let script: oculum_scene::Script = oculum_scene::Script::parse(&fs::read_to_string(format!("{out}/beat.json")).unwrap()).unwrap();
            finish(heart::check::run(&h, &rig, &scene, &script));
        }
        ["heart-probe", body] => {
            let h = heart::parts::Heart::build(body);
            let rig = heart::rig::Rig::build(&h, &oculum_physiology::CardiacCycle::RESTING);
            for (c, d) in [(v3(-23., -25., -9.), V3::X), (v3(-23., -25., -9.), V3::Y), (v3(-23., -25., -9.), V3::Z)] {
                for i in -5..=5 {
                    let p = c + d * (i as f32 * 0.6);
                    println!("{:5.1} {:5.1} {:5.1}  lv {:5.1} rv {:5.1} wall {:5.1}  {:?}", p.x, p.y, p.z, h.lv.at(p), h.rv.at(p), h.wall.at(p), rig.ventricle(p));
                }
                println!();
            }
        }
        ["heart-slices", body, out] => heart_slices(body, out),
        ["slices", dir, out] => slices(dir, out),
        ["implants", scan, body, out] => implants(scan, body, out),
        ["bake", scan, body, out] => bake(scan, body, out, None),
        ["bake", scan, body, out, only] => bake(scan, body, out, Some(only)),
        ["script", scan, body, out] => {
            let k = knee::parts::Knee::build(scan, body);
            let script = knee::steps::Author::new(&k).script();
            let scene = oculum_scene::Scene::read(&fs::read(format!("{out}/knee.osc")).unwrap()).unwrap();
            for p in script.problems(&scene) {
                println!("script: {p}");
            }
            fs::write(format!("{out}/guide.json"), script.write()).unwrap();
        }
        ["check", scan, body, out] => {
            let k = knee::parts::Knee::build(scan, body);
            let scene = oculum_scene::Scene::read(&fs::read(format!("{out}/knee.osc")).unwrap()).unwrap();
            let script: oculum_scene::Script = oculum_scene::Script::parse(&fs::read_to_string(format!("{out}/guide.json")).unwrap()).unwrap();
            let r = knee::check::run(&k, &scene, &script, &k.whole_skin(body));
            finish(r);
        }
        ["knee-probe", scan, body] => {
            let k = knee::parts::Knee::build(scan, body);
            knee::steps::probe(&k);
        }
        ["leg", body] => {
            // Where the body atlas skin lies relative to its own right femur.
            let m = import::obj(format!("{body}/bodyparts3d/skin--skin--FJ2810.obj"));
            let f = import::obj(format!("{body}/right-leg/bone--femur.r.obj"));
            for (n, m) in [("skin", &m), ("femur", &f)] {
                let b = m.v.iter().fold(field::Bounds::new(m.v[0], m.v[0]), |b, &p| b.union(field::Bounds::new(p, p)));
                println!("{n}: {} vertices, {:?} to {:?}, open edges {}", m.v.len(), b.min, b.max, m.open_edges());
            }
            let region = field::Bounds::new(v3(-260., -5., -170.), v3(8., 800., 190.));
            let raw = import::field(&m, Some(region), 2.);
            let far = import::filled(&m, Some(region), 2., v3(-255., 700., 180.));
            for y in [100., 200., 300., 400., 450., 500., 600., 700., 780.] {
                let row = |f: &field::Field| (0..14).map(|i| format!("{:5.0}", f.at(v3(-240. + i as f32 * 19., y, -20.)))).collect::<String>();
                println!("y {y}: raw {}\n      filled {}", row(&raw), row(&far));
            }
        }
        ["plan", scan, body] => plan(scan, body),
        ["zoom", scan, out, ref cuts @ ..] => zoom(scan, out, cuts),
        ["look", scan, body, out] => look(scan, body, out),
        _ => println!("slices <atlas dir> <out.png>"),
    }
}
