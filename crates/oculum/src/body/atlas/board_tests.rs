use super::*;
use oculum_stage::reproject::rotate_vec;

const ROOM: Room = Room { bounds: [240., 80., 1040., 720.], corner: [820., 676., 1040., 900.] };

/// Points on an upright body of three rounded blocks, 1 unit wide: a stand-in for the skeleton.
fn body() -> Vec<[f32; 3]> {
    crowd(22)
}
fn crowd(n: usize) -> Vec<[f32; 3]> {
    (0..n)
        .map(|i| {
            let (a, y) = (i as f32 * 2.39996, i as f32 / (n - 1) as f32 * 2. - 1.);
            let r = 0.32 + 0.12 * (y * 5.).cos();
            [r * a.sin(), y, r * a.cos()]
        })
        .collect()
}
fn turned(p: [f32; 3], turn: f32) -> [f32; 3] {
    rotate_vec(p, turn, 0.)
}
fn spot([x, y, _]: [f32; 3]) -> Point {
    [640. + x * 290., 400. - y * 290.]
}

struct Scene {
    body: Vec<[f32; 3]>,
    board: Board,
    now: f64,
    pose: u64,
}
impl Scene {
    fn new() -> Self {
        Self { body: body(), board: Board::default(), now: 1000., pose: 1 }
    }
    /// One display frame of the body at a turn. What faces away is hidden, as a renderer says.
    fn frame(&mut self, turn: f32, resting: bool) -> (Vec<Drawn>, Option<f64>) {
        let found: Vec<Found> = self
            .body
            .iter()
            .enumerate()
            .filter(|(_, p)| turned(**p, turn)[2] > 0.02)
            .map(|(id, p)| Found { id, point: *p, rank: id as u32 })
            .collect();
        self.pose = turn.to_bits().into();
        self.now += 16.;
        let view = View {
            key: 7,
            pose: self.pose,
            news: self.now as u64,
            resting,
            held: !resting,
            playing: false,
            calm: false,
            room: ROOM,
            most: 14,
            widest: 150.,
            page: 0,
            found: &found,
            name: &|id| format!("Structure number {id}"),
            place: &|_, p| Some(spot(turned(p, turn))),
        };
        self.board.frame(&view, self.now)
    }
    fn rest(&mut self, turn: f32) -> Vec<Drawn> {
        for _ in 0..70 {
            self.frame(turn, true);
        }
        let (drawn, again) = self.frame(turn, true);
        assert_eq!(again, None, "nothing goes on at rest");
        drawn
    }
}
fn along(d: &Drawn) -> Point {
    [d.line[2][0] - d.line[0][0], d.line[2][1] - d.line[0][1]]
}
fn tidy(drawn: &[Drawn]) {
    for (i, a) in drawn.iter().enumerate() {
        assert!(signs::length(along(a)) <= signs::LONGEST);
        for b in &drawn[..i] {
            let place = |d: &Drawn| signs::Placed { at: d.line[0], offset: along(d), size: [d.rect[2] - d.rect[0], d.rect[3] - d.rect[1]] };
            assert!(!signs::conflict(&place(a), &place(b)), "{} and {}", a.name, b.name);
        }
    }
    let level = drawn.iter().filter(|d| signs::slope(along(d)) <= 15.).count();
    assert!(level * 5 >= drawn.len() * 4, "{level} of {}", drawn.len());
}

/// A quarter turn: labels stay on their points as one piece, lines stay short and level, and what
/// goes out of sight fades.
#[test]
fn a_quarter_turn_carries_the_labels_along() {
    let mut scene = Scene::new();
    let start = scene.rest(0.);
    assert!(start.len() >= 8, "{}", start.len());
    tidy(&start);
    let mut last = start.clone();
    let steps = 90;
    for i in 1..=steps {
        let turn = i as f32 / steps as f32 * std::f32::consts::FRAC_PI_2;
        let (drawn, _) = scene.frame(turn, false);
        for d in &drawn {
            let point = spot(turned(body()[d.id], turn));
            assert!((d.line[0][0] - point[0]).hypot(d.line[0][1] - point[1]) < 0.01, "on its point");
            assert!(signs::length(along(d)) <= signs::LONGEST);
            let Some(before) = last.iter().find(|b| b.id == d.id) else { continue };
            // Text and point move together, by what the surface moves.
            assert_eq!(along(d).map(f32::round), along(before).map(f32::round), "one piece");
            assert!((d.rect[0] - before.rect[0]).hypot(d.rect[1] - before.rect[1]) < 4., "{}", d.name);
            assert!((d.alpha - before.alpha).abs() < 0.25);
        }
        let level = drawn.iter().filter(|d| signs::slope(along(d)) <= 15.).count();
        assert!(level * 5 >= drawn.len() * 4);
        last = drawn;
    }
    // Hidden for longer than a fade takes: no label.
    for _ in 0..12 {
        last = scene.frame(std::f32::consts::FRAC_PI_2, false).0;
    }
    assert!(last.iter().all(|d| turned(body()[d.id], std::f32::consts::FRAC_PI_2)[2] > 0.02));
    // At rest everything in sight has its label again, and nothing covers anything.
    let end = scene.rest(std::f32::consts::FRAC_PI_2);
    tidy(&end);
    assert!(end.len() >= 8 && end.iter().any(|d| start.iter().all(|s| s.id != d.id)), "what came into view");
}

/// Overlaps that a turn has left are resolved by a glide or a fade, never by a jump.
#[test]
fn after_a_turn_labels_settle_without_a_jump() {
    let mut scene = Scene::new();
    scene.rest(0.);
    scene.frame(0.9, false);
    let mut last = scene.frame(0.9, true).0;
    for _ in 0..90 {
        let drawn = scene.frame(0.9, true).0;
        for d in &drawn {
            let Some(b) = last.iter().find(|b| b.id == d.id) else {
                assert!(d.alpha < 0.2, "{} appears at {}", d.name, d.alpha);
                continue;
            };
            let way = (d.rect[0] - b.rect[0]).hypot(d.rect[1] - b.rect[1]);
            assert!(way < 9. || b.alpha.min(d.alpha) < 0.2, "{} moves by {way} at {}", d.name, d.alpha);
        }
        last = drawn;
    }
    tidy(&last);
}

/// The owner's wish: when the movement stops, every label goes once to the nearer free side of its
/// point, level with it, and is there after about 0.3 s.
#[test]
fn after_a_turn_every_label_is_on_its_nearest_free_side() {
    for (degrees, points) in [(30f32, 22), (90., 22), (180., 22), (30., 80), (90., 80), (180., 80)] {
        let mut scene = Scene { body: crowd(points), ..Scene::new() };
        scene.rest(0.);
        let end = degrees.to_radians();
        for i in 1..=30 {
            scene.frame(end * i as f32 / 30., false);
        }
        // From 0.35 s on nothing changes, although the renderer sends news with every frame.
        let mut after = Vec::new();
        for i in 1..=80 {
            let drawn = scene.frame(end, true).0;
            if i as f64 * 16. >= SETTLE + signs::GLIDE + 50. {
                let now: Vec<_> = drawn.iter().map(|d| (d.id, d.rect.map(f32::to_bits), d.alpha.to_bits())).collect();
                assert!(after.is_empty() || after == now, "{degrees}: a second change after {} ms", i * 16);
                after = now;
            }
        }
        let drawn = scene.frame(end, true).0;
        tidy(&drawn);
        let shown: Vec<f32> = crowd(points).iter().map(|p| turned(*p, end)).filter(|p| p[2] > 0.02).map(|p| spot(p)[0]).collect();
        let middle = (shown.iter().copied().fold(f32::MAX, f32::min) + shown.iter().copied().fold(f32::MIN, f32::max)) * 0.5;
        let placed = |d: &Drawn, offset: Point| signs::Placed { at: d.line[0], offset, size: [d.rect[2] - d.rect[0], d.rect[3] - d.rect[1]] };
        for d in &drawn {
            let from = d.line[0][0] - middle;
            if from.abs() < 24. || from * along(d)[0] > 0. {
                continue;
            }
            // On the other side only if every level place on this one is taken.
            let taken = [30f32, 44., 60., 74., 86.].iter().all(|x| {
                let there = placed(d, [x.copysign(from), 0.]);
                ROOM.edge(signs::text_rect(there.at, there.offset, there.size)) < 1. || drawn.iter().any(|o| o.id != d.id && signs::conflict(&there, &placed(o, along(o))))
            });
            assert!(taken, "{degrees}: {} hangs on the far side", d.name);
        }
        let flat = drawn.iter().filter(|d| along(d)[1] == 0.).count();
        let longest = drawn.iter().map(|d| signs::length(along(d))).fold(0., f32::max);
        println!("{points} points, {degrees} degrees: {} labels, {flat} exactly horizontal, longest line {longest:.0}", drawn.len());
        assert!(flat * 10 >= drawn.len() * 7, "{flat} of {}", drawn.len());
    }
}

#[test]
fn a_tiny_movement_moves_no_label() {
    let mut scene = Scene::new();
    let before = scene.rest(0.6);
    scene.frame(0.606, false);
    let after = scene.rest(0.606);
    for d in &before {
        let now = after.iter().find(|a| a.id == d.id).expect("it stays");
        assert_eq!(along(d).map(f32::round), along(now).map(f32::round), "{}", d.name);
    }
}

impl Scene {
    /// Turns to `to` with the button down, one frame every 16 ms.
    fn drag(&mut self, from: f32, to: f32) -> Vec<Drawn> {
        (1..=30).map(|i| self.frame(from + (to - from) * i as f32 / 30., false).0).last().unwrap()
    }
    /// Holds still for `ms`, but for a tremble of the hand of about 2 points.
    fn hold(&mut self, turn: f32, ms: usize) -> Vec<Drawn> {
        (0..ms / 16).map(|i| self.frame(turn + [0., 0.005, -0.004][i % 3], false).0).last().unwrap()
    }
}
/// How the labels hang: which, and at what offsets.
fn hang(drawn: &[Drawn]) -> Vec<(usize, Point)> {
    drawn.iter().map(|d| (d.id, along(d).map(f32::round))).collect()
}

/// Held still with the button down, the view is at rest: labels are placed as after a release.
#[test]
fn a_view_held_still_gets_its_labels_placed() {
    let (mut held, mut released) = (Scene::new(), Scene::new());
    for s in [&mut held, &mut released] {
        s.rest(0.);
        s.drag(0., 1.2);
    }
    let carried = hang(&held.hold(1.2, 200));
    assert!(hang(&held.frame(1.2, false).0).iter().all(|l| carried.contains(l)), "not yet");
    let (now, again) = (held.hold(1.2, 800), held.frame(1.2, false).1);
    let after = released.rest(1.2);
    assert_eq!(hang(&now), hang(&after));
    assert_ne!(hang(&now), carried, "something has been placed");
    tidy(&now);
    assert_eq!(again, None, "nothing goes on while it is held");
}

#[test]
fn after_a_hold_the_movement_goes_on_without_a_jump() {
    let mut scene = Scene::new();
    scene.rest(0.);
    scene.drag(0., 1.2);
    // 330 ms: the labels have just started to glide and to fade over.
    let mut last = scene.hold(1.2, 330);
    for i in 1..=60 {
        let turn = 1.2 + i as f32 * 0.012;
        let drawn = scene.frame(turn, false).0;
        for d in &drawn {
            let point = spot(turned(body()[d.id], turn));
            assert!((d.line[0][0] - point[0]).hypot(d.line[0][1] - point[1]) < 0.01, "on its tissue");
            let Some(b) = last.iter().find(|b| b.id == d.id) else {
                assert!(d.alpha < 0.25, "{} appears at {}", d.name, d.alpha);
                continue;
            };
            let way = (d.rect[0] - b.rect[0]).hypot(d.rect[1] - b.rect[1]);
            assert!(way < 12. || b.alpha.min(d.alpha) < 0.25, "{} moves by {way} at {}", d.name, d.alpha);
            // The glide has ended by then, and nothing new begins.
            assert!(i < 20 || (0..2).all(|k| (along(d)[k] - along(b)[k]).abs() < 0.01), "{} is placed while it moves", d.name);
        }
        last = drawn;
    }
}

#[test]
fn a_release_after_a_hold_places_nothing_again() {
    let mut scene = Scene::new();
    scene.rest(0.);
    scene.drag(0., 1.2);
    let held = scene.hold(1.2, 900);
    for _ in 0..60 {
        let now = scene.frame(1.2, true).0;
        assert_eq!(hang(&now), hang(&held));
        assert!(now.iter().all(|d| d.alpha == held.iter().find(|h| h.id == d.id).unwrap().alpha));
    }
}

/// A renderer that picks another point: small corrections slip in, large ones fade over.
#[test]
fn another_point_does_not_make_a_label_jump() {
    let mut board = Board::default();
    let mut now = 0.;
    let mut show = |x: f32| {
        now += 16.;
        let found = [Found { id: 3, point: [x, 0., 0.], rank: 0 }];
        let view = View { key: 1, pose: 1, news: now as u64, resting: true, held: false, playing: true, calm: false, room: ROOM, most: 6, widest: 112., page: 0, found: &found, name: &|_| "Femur".into(), place: &|_, p| Some([600. + p[0], 300.]) };
        board.frame(&view, now).0.first().cloned()
    };
    let mut last = None;
    for x in [0., 12., 12., 200.] {
        for _ in 0..40 {
            let drawn = show(x);
            if let (Some(a), Some(b)) = (&last, &drawn) {
                let (a, b): (&Drawn, &Drawn) = (a, b);
                let way = (a.rect[0] - b.rect[0]).abs();
                assert!(way < 4. || a.alpha.min(b.alpha) < 0.2, "{way} at {} and {}", a.alpha, b.alpha);
            }
            last = drawn;
        }
        assert!((last.as_ref().unwrap().line[0][0] - 600. - x).abs() < 0.5);
    }
}

/// A step of the knee operation while it plays, with its own models, joints and camera: every label
/// goes with its tissue, on a short level line, and one whose point faces away is gone.
#[test]
fn labels_go_with_the_tissue_of_a_playing_guide() {
    use oculum_scene::{Camera, Scene as Model, V3, script::Script};
    use std::io::Read;
    let pack = concat!(env!("CARGO_MANIFEST_DIR"), "/../../apps/web/packs/zoom-knee-surgery/");
    let mut bytes = Vec::new();
    flate2::read::GzDecoder::new(std::fs::File::open(format!("{pack}knee.osc.gz")).unwrap()).read_to_end(&mut bytes).unwrap();
    let (model, script) = (Model::read(&bytes).unwrap(), Script::parse(&std::fs::read_to_string(format!("{pack}guide.json")).unwrap()).unwrap());
    let (w, h) = (1280f32, 800f32);
    let project = |c: &Camera, p: V3| {
        let back = (c.eye - c.target).unit();
        let right = c.up.cross(back).unit();
        let d = p - c.eye;
        let half = -d.dot(back) * (c.fov.to_radians() * 0.5).tan();
        (half > 1e-3).then(|| [w * (0.5 + 0.5 * d.dot(right) / (half * w / h)), h * (0.5 - 0.5 * d.dot(back.cross(right)) / half)])
    };
    for key in ["distal-femur", "trial"] {
        let step = script.step(key).unwrap();
        let seconds = script.steps[step].seconds;
        let count = script.steps[step].labels.len();
        // A point on each labelled structure that faces the camera at the start, and its joint.
        let first = script.frame(&model, step, 0., None);
        let towards = |c: &Camera, p: V3| (c.eye - p).unit();
        let points: Vec<(usize, usize, V3, V3)> = (0..count)
            .filter_map(|label| {
                let all = model.parts.iter().enumerate().filter(|(i, _)| first.label[*i] == label as u32 + 1 && first.opacity[*i] > 0.5);
                all.flat_map(|(_, part)| (0..part.vertices).step_by(7).map(|i| model.vertex(part, i)))
                    .map(|v| (label, v.joints[0] as usize, v.pos, v.normal))
                    .filter_map(|(l, j, p, n)| {
                        let at = project(&first.camera, first.joints[j].apply(p))?;
                        let faces = first.joints[j].direction(n).unit().dot(towards(&first.camera, first.joints[j].apply(p)));
                        (faces > 0.5).then_some(((at[0] - w * 0.5).hypot(at[1] - h * 0.5), (l, j, p, n)))
                    })
                    .min_by(|a, b| a.0.total_cmp(&b.0))
                    .map(|x| x.1)
            })
            .collect();
        assert!(points.len() >= 2, "{key}: {}", points.len());
        // The renderer looks 24 times a second; the page draws 60 times.
        let mut track = signs::Track::default();
        let at = |t: f32| script.frame(&model, step, t, None);
        for i in 0..=(seconds * 24.) as usize {
            let t = i as f32 / 24.;
            let f = at(t);
            let seen = points.iter().filter(|(_, j, p, n)| f.joints[*j].direction(*n).unit().dot(towards(&f.camera, f.joints[*j].apply(*p))) > 0.);
            track.add(t, seen.map(|(l, j, p, _)| (*l, f.joints[*j].apply(*p).arr())).collect());
        }
        let mut board = Board::default();
        let mut last: Vec<(Drawn, Point)> = Vec::new();
        let mut most = 0;
        for i in 0..(seconds.min(6.) * 60.) as usize {
            let t = i as f32 / 60.;
            let (camera, truth) = (script.steps[step].camera_at(t), at(t));
            let place = |_: usize, [x, y, z]: [f32; 3]| project(&camera, V3 { x, y, z });
            let found: Vec<Found> = (0..count).filter_map(|id| Some(Found { id, point: track.at(id, t, None)?, rank: id as u32 })).collect();
            let view = View { key: 1, pose: 1, news: (t * 24.) as u64, resting: true, held: false, playing: true, calm: false, room: ROOM, most: 14, widest: 150., page: 0, found: &found, name: &|id| script.steps[step].labels[id].key.clone(), place: &place };
            let (drawn, again) = board.frame(&view, t as f64 * 1000.);
            assert!(drawn.is_empty() || again.is_some(), "it goes on while the step plays");
            let now: Vec<(Drawn, Point)> = drawn.into_iter().map(|d| { let p = d.line[0]; (d, p) }).collect();
            for (d, p) in &now {
                assert!(signs::length(along(d)) <= signs::LONGEST);
                assert!(found.iter().any(|f| f.id == d.id) || d.alpha < 1., "hidden: {}", d.name);
                if let Some((b, q)) = last.iter().find(|(b, _)| b.id == d.id) {
                    let (text, point) = ((d.rect[0] - b.rect[0]).hypot(d.rect[1] - b.rect[1]), (p[0] - q[0]).hypot(p[1] - q[1]));
                    assert!((text - point).abs() < 3.5 || d.alpha.min(b.alpha) < 0.2, "{key} {t}: {} moves {text}, its point {point}", d.name);
                }
                // The point drawn is the point on the tissue, also between two looks of the renderer.
                let &(_, j, rest, _) = points.iter().find(|x| x.0 == d.id).unwrap();
                let [x, y] = project(&camera, truth.joints[j].apply(rest)).unwrap();
                assert!((p[0] - x).hypot(p[1] - y) < 5., "{key} {t}: {} is {} beside its place", d.name, (p[0] - x).hypot(p[1] - y));
            }
            let level = now.iter().filter(|(d, _)| signs::slope(along(d)) <= signs::LEVEL_SLOPE).count();
            assert!(now.len() < 3 || level * 5 >= now.len() * 4, "{key}: {level} of {}", now.len());
            most = most.max(now.len());
            last = now;
        }
        assert!(most >= 2, "{key}: {most} labels");
    }
}
