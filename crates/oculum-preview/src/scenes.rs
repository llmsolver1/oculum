//! Test scenes for judging the renderer by eye.
use crate::shape::*;
use oculum_scene::script::{Camera, Cut, Ghost, Key, Label, Script, Step, Track};
use oculum_scene::{Joint, Scene, V3, math::v3, presets};

fn camera(eye: V3, target: V3, fov: f32) -> Camera {
    Camera { eye, target, fov, up: V3::Y }
}
fn step(key: &str, show: &[&str], camera: Camera) -> Step {
    Step { key: key.into(), show: show.iter().map(|s| s.to_string()).collect(), camera, ..Default::default() }
}
fn script(steps: Vec<Step>) -> Script {
    Script { schema: 1, scene: String::new(), steps }
}

/// A sphere and a bent, folded slab for every preset.
pub fn materials() -> (Scene, Script) {
    let mut stage = Stage::new("materials");
    let all = presets::all();
    let columns = 7;
    for (i, m) in all.iter().enumerate() {
        let c = v3((i % columns) as f32 * 40. - 120., 60. - (i / columns) as f32 * 40., 0.);
        let id = stage.material(m.clone());
        let ball = move |p: V3| {
            let q = p - c;
            // A shallow groove and a thin rim show occlusion and light passing through.
            let body = smax(sphere(q, V3::ZERO, 14.), -capsule(q, v3(-16., -5., 9.), v3(16., -7., 13.), 2.6, 2.6), 1.5);
            let fin = smax(ellipsoid(q, v3(9., 8., 0.), v3(9., 9., 3.2)), -sphere(q, V3::ZERO, 12.), 1.);
            smin(body, fin, 1.6)
        };
        let half = v3(20., 20., 18.);
        let wear = move |p: V3, _: V3| match m.key.as_str() {
            "cancellous-bone" => ((p - c).len() - 11.).max(0.) * 0.0 + ((p.y - c.y - 6.) / 6.).clamp(0., 1.),
            "cartilage" => ((c.x + 2. - p.x) / 14.).clamp(0., 1.),
            _ => 0.,
        };
        stage.add(
            &m.key,
            id,
            &Build {
                field: &ball,
                min: c - half,
                max: c + half,
                cell: 0.7,
                tangent: &|p| (p - c).cross(v3(0.15, 0.1, 1.)).unit_or(V3::X),
                wear: &wear,
                skin: &still,
            },
        );
    }
    let mut s = step("all", &["*"], camera(v3(0., 0., 640.), V3::ZERO, 16.));
    s.labels = all.iter().map(|m| Label { key: m.key.clone(), parts: vec![m.key.clone()] }).collect();
    (stage.scene, script(vec![s]))
}

fn belly(t: f32, k: f32) -> V3 {
    // Centre line of muscle `k`: attached to a tendon at both ends and bowed forward.
    let s = (t * std::f32::consts::PI).sin();
    v3((k - 1.) * 21. + (k - 1.) * s * 5., 85. - 150. * t, 6. + 15. * s - (k - 1.).abs() * 5.)
}
/// Muscles that turn into tendons, over bone, with fat, a vessel and a nerve.
pub fn tissue() -> (Scene, Script) {
    let mut stage = Stage::new("tissue");
    let (muscle, tendon, bone) = (stage.preset("muscle"), stage.preset("tendon"), stage.preset("cortical-bone"));
    let (fat, artery, vein, nerve) = (stage.preset("fat"), stage.preset("artery"), stage.preset("vein"), stage.preset("nerve"));
    let (skin, steel, capsule_) = (stage.preset("skin"), stage.preset("instrument-steel"), stage.preset("capsule"));
    let spine = |p: V3, k: f32| -> (f32, f32) {
        (0..=60)
            .map(|i| i as f32 / 60.)
            .map(|t| ((p - belly(t, k)).len(), t))
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .unwrap()
    };
    let near = |p: V3, k: f32| {
        let (_, t) = spine(p, k);
        let step = 1. / 60.;
        (-4..=4)
            .map(|i| (t + i as f32 * step * 0.25).clamp(0., 1.))
            .map(|t| ((p - belly(t, k)).len(), t))
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .unwrap()
    };
    for k in 0..3 {
        let k = k as f32;
        let radius = |t: f32| 3.4 + 9.2 * (t * std::f32::consts::PI).sin().max(0.).powf(1.3);
        let along = move |p: V3| {
            let (_, t) = spine(p, k);
            belly((t + 0.02).min(1.), k) - belly((t - 0.02).max(0.), k)
        };
        let body = move |p: V3| {
            let (d, t) = near(p, k);
            (d - radius(t) - 0.5 * lumps(p, 6.)) * 0.8
        };
        let lo = v3((k - 1.) * 26. - 20., -78., -12.);
        let hi = v3((k - 1.) * 26. + 20., 98., 40.);
        let edge = |p: V3| 3. * lumps(p, 3.);
        let red = move |p: V3| smax(smax(body(p), p.y - 58. - edge(p), 1.), -38. - p.y - edge(p), 1.);
        let white = move |p: V3| {
            let inner = body(p) + 0.45;
            let upper = 54. + edge(p) - p.y;
            let lower = p.y + 34. - edge(p);
            smax(inner, upper.min(lower), 1.)
        };
        let build = |field| Build { field, min: lo, max: hi, cell: 0.9, tangent: &along, wear: &no_wear, skin: &still };
        stage.add(&format!("muscle-{k}"), muscle, &build(&red));
        stage.add(&format!("tendon-{k}"), tendon, &build(&white));
    }
    let up = |_: V3| V3::Y;
    let shaft = |p: V3| {
        let r = 13. + 7. * ((p.y.abs() - 50.) / 40.).clamp(0., 1.).powi(2);
        capsule(p, v3(0., -130., -14.), v3(0., 130., -14.), 0., 0.) - r - 0.25 * lumps(p, 9.)
    };
    let bound = |field, min, max, cell| Build { field, min, max, cell, tangent: &up, wear: &no_wear, skin: &still };
    let shaft_cut = |p: V3| smax(shaft(p), p.y.abs() - 112., 0.6);
    stage.add("bone", bone, &bound(&shaft_cut, v3(-32., -115., -46.), v3(32., 115., 18.), 1.));
    let pad = |p: V3| {
        let d = smin(ellipsoid(p, v3(-20., -62., 14.), v3(20., 18., 11.)), ellipsoid(p, v3(14., -70., 12.), v3(26., 15., 10.)), 6.);
        d - 1.3 * lumps(p, 3.2)
    };
    stage.add("fat", fat, &bound(&pad, v3(-48., -92., -4.), v3(48., -36., 32.), 0.8));
    for (key, id, x, r) in [("artery", artery, 0., 2.6), ("vein", vein, 6.2, 3.2), ("nerve", nerve, -6.4, 2.2)] {
        let line = move |t: f32| v3(-34. + x * 0.9 + 5. * (t * 5.).sin(), 95. - 190. * t, 22. + x * 0.15 + 4. * (t * 7.).cos());
        let tube = move |p: V3| {
            (0..40)
                .map(|i| capsule(p, line(i as f32 / 40.), line((i + 1) as f32 / 40.), r, r))
                .fold(f32::MAX, f32::min)
        };
        let along = move |p: V3| {
            let t = ((95. - p.y) / 190.).clamp(0., 1.);
            line(t + 0.01) - line(t - 0.01)
        };
        stage.add(
            key,
            id,
            &Build { field: &tube, min: v3(-54., -98., 8.), max: v3(-14., 98., 36.), cell: 0.75, tangent: &along, wear: &no_wear, skin: &still },
        );
    }
    // A skin shell with a window, and a retractor hook.
    let limb = |p: V3| capsule(v3(p.x * 0.86, p.y, p.z), v3(0., -160., 0.), v3(0., 160., 0.), 46., 46.) + 0.4 * lumps(p, 22.);
    let shell = |p: V3| {
        let d = limb(p);
        let window = ellipsoid(p, v3(0., 5., 52.), v3(47., 84., 60.));
        smax(smax(d, -(d + 4.6), 1.), -window, 2.).max(p.y.abs() - 125.)
    };
    stage.add("skin", skin, &bound(&shell, v3(-60., -128., -52.), v3(60., 128., 52.), 1.1));
    let under = |p: V3| {
        let d = limb(p) + 4.4;
        let window = ellipsoid(p, v3(0., 5., 52.), v3(44., 81., 60.));
        smax(smax(d + 0.9 * lumps(p, 3.4), -(d + 6.), 1.), -window, 2.).max(p.y.abs() - 124.6)
    };
    stage.add("subcutis", fat, &bound(&under, v3(-60., -128., -52.), v3(60., 128., 52.), 1.1));
    let sheet = |p: V3| smax(ellipsoid(p, v3(16., 72., 16.), v3(24., 26., 12.)) - 0.8 * lumps(p, 5.), -ellipsoid(p, v3(16., 66., 13.), v3(24., 26., 12.)), 1.6);
    stage.add("capsule", capsule_, &bound(&sheet, v3(-12., 44., 0.), v3(44., 102., 34.), 0.6));
    let hook = |p: V3| {
        let blade = block(p, v3(44., 8., 40.), v3(1.1, 9., 16.), 1.);
        let foot = block(p, v3(40.6, 8., 25.), v3(4.4, 9., 1.1), 1.);
        let arm = block(p, v3(68., 8., 55.), v3(26., 5., 1.4), 1.2);
        blade.min(foot).min(arm)
    };
    stage.add("retractor", steel, &Build { tangent: &|_| V3::X, ..bound(&hook, v3(30., -4., 18.), v3(98., 20., 60.), 0.6) });
    let full = camera(v3(-90., 60., 470.), v3(0., 0., 5.), 30.);
    let mut a = step("open", &["*"], full);
    a.labels = vec![
        Label { key: "muscle".into(), parts: vec!["muscle-1".into()] },
        Label { key: "fat".into(), parts: vec!["fat".into()] },
    ];
    let mut ghost = step("ghost", &["muscle*", "tendon*", "bone", "artery", "vein", "nerve", "fat", "capsule"], full);
    ghost.ghost = vec![Ghost { parts: vec!["skin".into(), "subcutis".into()], opacity: 0.16 }];
    let close = step("close", &["*"], camera(v3(-55., 45., 230.), v3(-8., 28., 15.), 24.));
    let macro_ = step("macro", &["*"], camera(v3(-10., 62., 130.), v3(2., 48., 18.), 22.));
    (stage.scene, script(vec![a, close, macro_, ghost]))
}

/// A sawn femur end, a polished condyle, cement and plastic.
pub fn bone() -> (Scene, Script) {
    let mut stage = Stage::new("bone");
    let ids: Vec<u16> = ["cortical-bone", "cancellous-bone", "cartilage", "cobalt-chrome", "polyethylene", "cement", "saw-blade", "titanium", "ligament"]
        .iter()
        .map(|k| stage.preset(k))
        .collect();
    let end = |p: V3| {
        let shaft = capsule(p, v3(0., 40., -4.), v3(0., 140., -6.), 15., 14.);
        let flare = ellipsoid(p, v3(0., 22., -4.), v3(33., 34., 24.));
        let lobes = smin(ellipsoid(p, v3(-20., 0., -8.), v3(15., 21., 30.)), ellipsoid(p, v3(20., -1., -8.), v3(15., 22., 31.)), 5.);
        let notch = ellipsoid(p, v3(0., -14., -22.), v3(8., 17., 26.));
        smax(smin(smin(shaft, flare, 16.), lobes, 9.), -notch, 4.) - 0.3 * lumps(p, 8.)
    };
    let plane = 1.5;
    let rim = move |p: V3, _: V3| (1. + end(p) / 5.5).clamp(0., 1.);
    let up = |_: V3| V3::Y;
    let across = |_: V3| V3::X;
    let bound = |field, min, max, cell, wear| Build { field, min, max, cell, tangent: &up, wear, skin: &still };
    let (lo, hi) = (v3(-42., -30., -46.), v3(42., 100., 30.));
    // The distal end after the cut: cortex outside, spongy bone on the sawn face.
    let above = move |p: V3| smax(end(p), plane - p.y, 0.25);
    let shell = move |p: V3| above(p).max(plane + 0.35 - p.y);
    let face = move |p: V3| (above(p) + 0.05).max(p.y - plane - 3.);
    stage.add("femur", ids[0], &bound(&shell, lo, hi, 0.85, &no_wear));
    stage.add("femur-face", ids[1], &Build { tangent: &across, ..bound(&face, v3(-42., -2., -46.), v3(42., 8., 30.), 0.5, &rim) });
    // The piece that comes off, still wearing its cartilage.
    let below = move |p: V3| smax(end(p), p.y - plane, 0.25);
    stage.add("slab", ids[0], &bound(&below, lo, v3(42., 4., 30.), 0.7, &no_wear));
    let slab_top = move |p: V3| (below(p) + 0.05).max(plane - 3. - p.y);
    stage.add("slab-face", ids[1], &Build { tangent: &across, ..bound(&slab_top, v3(-42., -4., -46.), v3(42., 4., 30.), 0.5, &rim) });
    let gristle = move |p: V3| {
        let layer = smax(end(p) - 2.2, -(end(p) + 0.4), 0.8);
        smax(smax(layer, p.y - plane + 0.2, 0.6), -ellipsoid(p, v3(0., -14., -24.), v3(9.5, 19., 27.)), 1.)
    };
    let worn = |p: V3, _: V3| (1.15 - (p - v3(20., -22., 0.)).len() / 17.).clamp(0., 1.);
    stage.add("cartilage", ids[2], &bound(&gristle, v3(-44., -32., -48.), v3(44., 6., 32.), 0.6, &worn));
    // Condyle-like implant: two runners joined in front.
    let implant = |p: V3| {
        let lobe = |x: f32| {
            let q = p - v3(x, 0., 0.);
            let outer = ellipsoid(q, V3::ZERO, v3(13., 24., 32.));
            let inner = ellipsoid(q, v3(0., 5., 2.), v3(19., 22., 27.));
            smax(outer, -inner, 1.2)
        };
        let front = smax(ellipsoid(p, v3(0., 8., 6.), v3(33., 34., 27.)), -ellipsoid(p, v3(0., 9., 1.), v3(40., 38., 26.)), 1.2);
        let groove = ellipsoid(p, v3(0., 6., 38.), v3(9., 40., 9.));
        let d = smin(smin(lobe(-19.), lobe(19.), 5.), smax(front, -groove, 5.), 4.);
        smax(smax(d, p.y - 26., 1.), -ellipsoid(p, v3(0., -16., -20.), v3(7., 24., 28.)), 2.)
    };
    let shift = v3(100., 0., 0.);
    let moved = move |p: V3| implant(p - shift);
    stage.add("implant", ids[3], &bound(&moved, v3(60., -30., -40.), v3(140., 34., 42.), 0.55, &no_wear));
    let insert = move |p: V3| {
        let q = p - shift;
        let plate = smax(ellipsoid(q, v3(0., -28., 0.), v3(37., 60., 25.)), (q.y + 28.).abs() - 5.5, 1.4);
        let dish = |x: f32| ellipsoid(q, v3(x, -4., 0.), v3(15., 26., 33.));
        smax(plate, -dish(-19.).min(dish(19.)), 1.4)
    };
    stage.add("insert", ids[4], &bound(&insert, v3(60., -38., -30.), v3(140., -18., 30.), 0.5, &no_wear));
    let tray = move |p: V3| {
        let q = p - shift;
        let plate = smax(ellipsoid(q, v3(0., -36., 0.), v3(38., 60., 26.)), (q.y + 36.5).abs() - 2.4, 0.8);
        smin(plate, capsule(q, v3(0., -40., -2.), v3(0., -72., -2.), 7., 5.), 3.)
    };
    stage.add("tray", ids[7], &bound(&tray, v3(60., -80., -30.), v3(140., -33., 30.), 0.6, &no_wear));
    let mantle = move |p: V3| {
        let q = p - shift;
        smax(ellipsoid(q, v3(0., -41., 0.), v3(39.5, 60., 27.5)) - 0.6 * lumps(q, 4.), (q.y + 40.5).abs() - 1.8, 1.2)
    };
    stage.add("cement", ids[5], &bound(&mantle, v3(58., -45., -31.), v3(142., -37., 31.), 0.6, &no_wear));
    let blade = |p: V3| {
        let teeth = 1.2 * (p.x * 1.6).sin().abs();
        block(p, v3(0., 1.5, 62.), v3(12.5, 0.45, 34. + teeth * 0.), 0.2) + if p.z < 30. { teeth * 0.5 } else { 0. }
    };
    stage.add("saw", ids[6], &Build { tangent: &|_| V3::Z, ..bound(&blade, v3(-14., 0., 26.), v3(14., 3., 98.), 0.3, &no_wear) });
    let cord = |p: V3| {
        let c = v3(-36.5, p.y, -4. + 3. * (p.y * 0.04).sin());
        ellipsoid(p, v3(c.x, 0., c.z), v3(2.6, 46., 7.))
    };
    stage.add("ligament", ids[8], &bound(&cord, v3(-42., -48., -16.), v3(-30., 48., 10.), 0.6, &no_wear));
    stage.scene.joints.push(Joint { key: "slab".into(), parent: Some(0), pivot: V3::ZERO });
    stage.scene.joints.push(Joint { key: "saw".into(), parent: Some(0), pivot: V3::ZERO });
    let mut scene = stage.scene;
    for (part, joint) in [("slab", 1u8), ("slab-face", 1), ("cartilage", 1), ("saw", 2)] {
        attach(&mut scene, part, joint);
    }
    let femur = ["femur", "femur-face", "slab", "slab-face", "cartilage", "ligament"];
    let whole = step("whole", &femur, camera(v3(110., 60., 330.), v3(0., 20., -4.), 26.));
    let mut cutting = step("cutting", &[&femur[..], &["saw"]].concat(), camera(v3(70., 70., 190.), v3(0., 4., 5.), 24.));
    cutting.seconds = 4.;
    cutting.still = 2.;
    cutting.cuts = vec![Cut {
        parts: vec!["femur*".into(), "slab*".into(), "cartilage".into()],
        normal: V3::Y,
        offset: plane,
        toward: v3(0., 0., -1.),
        width: 1.4,
        progress: vec![[0., -34.], [4., 44.]],
    }];
    cutting.motion = vec![Track {
        joint: "saw".into(),
        keys: vec![
            Key { t: 0., shift: v3(0., 0., 6.), linear: true, ..Default::default() },
            Key { t: 4., shift: v3(0., 0., -72.), linear: true, ..Default::default() },
        ],
    }];
    let mut cut = step("cut", &femur, camera(v3(60., -150., 250.), v3(0., 0., -4.), 22.));
    cut.motion = vec![Track { joint: "slab".into(), keys: vec![Key { shift: v3(0., -34., 26.), turn: Some([1., 0., 0., 24.]), ..Default::default() }] }];
    let mut face = step("face", &["femur", "femur-face", "ligament"], camera(v3(24., -120., 60.), v3(-6., 0., -6.), 22.));
    face.up_from(V3::Z);
    let implants = step("implants", &["implant", "insert", "tray", "cement"], camera(v3(190., 70., 260.), v3(100., -16., 0.), 24.));
    (scene, script(vec![whole, cutting, cut, face, implants]))
}
trait UpFrom {
    fn up_from(&mut self, up: V3);
}
impl UpFrom for Step {
    fn up_from(&mut self, up: V3) {
        self.camera.up = up;
    }
}
fn attach(scene: &mut Scene, part: &str, joint: u8) {
    let p = scene.part(part).expect("part exists");
    let p = &scene.parts[p];
    let bytes = oculum_scene::format::VERTEX_BYTES;
    let from = p.first_vertex as usize * bytes;
    for v in scene.vertices[from..from + p.vertices as usize * bytes].chunks_exact_mut(bytes) {
        v[16..20].copy_from_slice(&[joint, 0, 0, 0]);
    }
}

/// A limb with two joints: skinning at a right angle.
pub fn bend() -> (Scene, Script) {
    let mut stage = Stage::new("bend");
    let (skin, muscle, bone) = (stage.preset("skin"), stage.preset("muscle"), stage.preset("cortical-bone"));
    stage.scene.joints.push(Joint { key: "knee".into(), parent: Some(0), pivot: v3(0., 0., -4.) });
    let weigh = |p: V3| {
        let w = oculum_scene::math::smooth(0.5 - p.y / 60.);
        ([0, 1, 0, 0], [1. - w, w, 0., 0.])
    };
    let up = |_: V3| V3::Y;
    let limb = |p: V3| capsule(p, v3(0., -120., 0.), v3(0., 120., 0.), 27., 34.);
    let shin = |p: V3| capsule(p, v3(14., -100., 4.), v3(14., 100., 4.), 9., 12.);
    let shaft = |p: V3| smin(capsule(p, v3(0., -120., -3.), v3(0., 120., -3.), 9., 10.), sphere(p, v3(0., 0., -4.), 15.), 12.);
    let part = |field, r: f32| Build {
        field,
        min: v3(-r, -160., -r),
        max: v3(r, 160., r),
        cell: 1.6,
        tangent: &up,
        wear: &no_wear,
        skin: &weigh,
    };
    stage.add("skin", skin, &part(&limb, 38.));
    stage.add("muscle", muscle, &part(&shin, 30.));
    stage.add("bone", bone, &part(&shaft, 24.));
    let mut s = step("bend", &["skin"], camera(v3(420., 60., 260.), v3(0., -20., 20.), 34.));
    s.seconds = 4.;
    s.still = 2.;
    s.motion = vec![Track {
        joint: "knee".into(),
        keys: vec![
            Key::default(),
            Key { t: 2., turn: Some([1., 0., 0., 90.]), ..Default::default() },
            Key { t: 4., ..Default::default() },
        ],
    }];
    let mut g = s.clone();
    g.key = "inside".into();
    g.show = vec!["muscle".into(), "bone".into()];
    g.ghost = vec![Ghost { parts: vec!["skin".into()], opacity: 0.25 }];
    (stage.scene, script(vec![s, g]))
}
