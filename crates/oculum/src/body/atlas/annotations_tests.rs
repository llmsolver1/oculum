use super::*;

/// Without depths a point is estimated. It lies on its structure, stays there in a turn, and goes
/// when the structure is no longer in the picture.
#[test]
fn points_are_estimated_for_a_renderer_without_depths() {
    let femur = catalog().parts.iter().position(|p| p.name.to_lowercase().contains("femur") && p.layer == 0).unwrap();
    let [low, high] = catalog().parts[femur].bounds;
    let middle: [f32; 3] = std::array::from_fn(|k| (low[k] + high[k]) * 0.5);
    let (stage, size) = ([800., 600.], [200u32, 150u32]);
    let camera = |yaw: f32| [middle[0], middle[1], middle[2], 0.35, yaw, 0., 0., 0.];
    let place = |p: [f32; 3], yaw: f32| {
        let v = rotate_vec(std::array::from_fn(|k| p[k] - middle[k]), yaw, 0.);
        [0.5 + 0.5 * v[0] / (0.35 * 800. / 600.), 0.5 - 0.5 * v[1] / 0.35]
    };
    // The bone as a bar in the middle of the picture.
    let ids: Vec<u16> = (0..size[0] * size[1]).map(|i| if (85..115).contains(&(i % size[0])) && (20..130).contains(&(i / size[0])) { femur as u16 + 1 } else { 0 }).collect();
    let first = estimate(&ids, size, camera(0.), stage, &[]);
    assert_eq!(first.iter().map(|s| s.id as usize).collect::<Vec<_>>(), [femur + 1]);
    let at = place(first[0].point, 0.);
    assert!((at[0] - first[0].at[0]).abs() < 0.01 && (at[1] - first[0].at[1]).abs() < 0.01, "{at:?} {:?}", first[0].at);
    let radius = (0..3).map(|k| (high[k] - low[k]) * 0.5).fold(0., f32::max);
    assert!((0..3).all(|k| (first[0].point[k] - middle[k]).abs() <= radius));
    let turned = estimate(&ids, size, camera(0.3), stage, &first);
    assert_eq!(turned[0].point, first[0].point, "the same point of the bone");
    assert!(estimate(&vec![0; ids.len()], size, camera(0.), stage, &first).is_empty());
}

/// Shows a playing view on a device that needs `ms` for a picture, as the worker does, and calls
/// `see` with every display frame: the time of the clock, the moment of the picture on the stage,
/// and the moments of all pictures that the page has heard of.
fn play(ms: f64, seconds: f64, cycle: Option<oculum_stage::phases::Cycle>, turns: bool, mut see: impl FnMut(f64, f64, &[f64])) {
    use oculum_stage::plan::{Clock, Next, Planner, View as Plan};
    const FRAME: f64 = 1000. / 60.;
    let mut planner: Planner<f64> = Planner::new();
    let plan = |key: u64| Plan {
        key,
        camera: key,
        clock: Clock { t: 0., at: 0., playing: true, end: cycle.is_none().then_some(seconds) },
        cycle,
        hand: turns,
        single: true,
        live: 10.,
        ..PLAN
    };
    let (mut known, mut busy): (Vec<f64>, Option<(f64, oculum_stage::plan::Draw)>) = (vec![], None);
    planner.show(plan(1), 0., None);
    for i in 0..(seconds * 60.) as u64 {
        let now = i as f64 * FRAME;
        // A hand turns the view for half a second, every two seconds: all pictures are lost.
        if turns && i % 120 < 30 {
            planner.show(plan(2 + i), now, busy.as_ref().map(|b| &b.1));
        }
        if let Some((end, draw)) = busy.filter(|b| b.0 <= now) {
            planner.done(draw, draw.t, Some(ms as f32), end);
            known.push(draw.t);
            busy = None;
        }
        if busy.is_none() && let Next::Draw(draw) = planner.next(now) {
            busy = Some((now + ms, draw));
        }
        if let Some(b) = planner.now(now) {
            let t = wire::Stage::moment(*b.picture, b.next.map(|(n, share)| (*n, share)), cycle.map_or(1., |c| f64::from(c.period)));
            see(now / 1000., t, &known);
        }
    }
}

/// The names of a playing guide are on their tissue in the picture that is on the screen, on fast
/// and slow devices, also after a turn. By the clock of the page they are not.
#[test]
fn guide_labels_belong_to_the_picture_on_the_stage() {
    use oculum_scene::{Scene as Model, V3, held::Moves, script::Script};
    use std::io::Read;
    let pack = concat!(env!("CARGO_MANIFEST_DIR"), "/../../apps/web/packs/zoom-knee-surgery/");
    let mut bytes = Vec::new();
    flate2::read::GzDecoder::new(std::fs::File::open(format!("{pack}knee.osc.gz")).unwrap()).read_to_end(&mut bytes).unwrap();
    let (model, script) = (Model::read(&bytes).unwrap(), Script::parse(&std::fs::read_to_string(format!("{pack}guide.json")).unwrap()).unwrap());
    for key in ["balance", "check", "distal-femur"] {
        let index = script.step(key).unwrap();
        let step = &script.steps[index];
        let first = script.frame(&model, index, 0., None);
        let held: Vec<_> = {
            let moves = Moves::new(&model, &first);
            (0..model.parts.len())
                .filter(|&p| first.label[p] != 0 && first.opacity[p] > 0.5)
                .filter_map(|p| {
                    let v = model.vertex(&model.parts[p], model.parts[p].vertices / 2);
                    Some((first.label[p] as usize, moves.hold(&model, &model.vertices[model.parts[p].bytes()], p, first.joints[v.joints[0] as usize].apply(v.pos))?))
                })
                .collect()
        };
        let cycle = (!step.once).then_some(oculum_stage::phases::Cycle { period: step.seconds, rate: 24. });
        let camera = step.camera_at(0.);
        let on_stage = |p: [f32; 3]| zoom::guide::place(&camera, p, 1.6).map(|[x, y]| [x * 1280., y * 800.]);
        for ms in [16., 100., 300.] {
            for turns in [false, true] {
                let (mut worst, mut before, mut count) = (0f32, 0f32, 0);
                let mut track = Track::default();
                let mut told = 0;
                let points = |t: f64| -> Vec<(usize, [f32; 3])> {
                    let frame = script.frame(&model, index, t as f32, None);
                    let moves = Moves::new(&model, &frame);
                    held.iter().enumerate().filter_map(|(i, (_, h))| Some((i, moves.place(h)?.arr()))).collect()
                };
                let mut frames = 0;
                play(ms, f64::from(step.seconds).min(6.), cycle, turns, |now, t, known| {
                    let wrap = |t: f64| if step.once { t } else { t.rem_euclid(f64::from(step.seconds)) };
                    for &k in &known[told..] {
                        track.add(wrap(k) as f32, points(k));
                    }
                    told = known.len();
                    frames += 1;
                    if frames % 3 != 0 {
                        return;
                    }
                    let period = cycle.map(|c| c.period);
                    for (i, truth) in points(wrap(t)) {
                        let Some(truth) = on_stage(truth) else { continue };
                        let far = |at: f64| {
                            let p = on_stage(track.at(i, at as f32, period)?)?;
                            Some((p[0] - truth[0]).hypot(p[1] - truth[1]))
                        };
                        if let Some(d) = far(t) {
                            worst = worst.max(d);
                            count += 1;
                        }
                        before = before.max(far(now).unwrap_or(0.));
                    }
                });
                println!("{key}, {ms} ms, {}: at most {worst:.1} points beside the tissue on the screen; by the clock {before:.1}", if turns { "turned" } else { "alone" });
                assert!(count > 50, "{key} {ms}: only {count} places");
                assert!(worst <= 3., "{key} {ms} ms: {worst} points");
            }
        }
    }
    let _ = V3::ZERO;
}

/// The heart beats, the body breathes and a leg walks: a point goes with the picture there too.
#[test]
fn atlas_labels_beat_breathe_and_walk_with_the_picture() {
    let base = living::Motion { breath: BREATH_REST, ..Default::default() };
    let heart = |t: f64| living::Motion { breathing: 2., t: t as f32, beat: 1.25, ..base };
    let breath = |t: f64| living::Motion { breathing: 2., t: t as f32, breath: breath_at(t), ..base };
    let leg = |t: f64| living::Motion { stride: Some((t as f32 / STRIDE + 0.75).fract()), ..base };
    type At<'a> = &'a dyn Fn(f64) -> living::Motion;
    // A point at rest, its segment, points of the stage per metre, and the period.
    let cases: [(&str, At, [f32; 3], u32, f32, f32); 3] = [
        ("heart", &heart, [0.05, 1.27, 0.05], 7, 5000., 0.8),
        ("breath", &breath, [0.05, 1.3, 0.1], 7, 1500., BREATH),
        ("leg", &leg, [0.08, 0.05, 0.03], 6, 700., STRIDE),
    ];
    for (name, motion, rest, segment, scale, period) in cases {
        let at = |m: living::Motion| living::place(rest, segment, false, &m);
        let far = |a: [f32; 3], b: [f32; 3]| (a[0] - b[0]).hypot(a[1] - b[1]).hypot(a[2] - b[2]) * scale;
        // The renderer sends the place at rest of what it saw at some moment.
        let sent = living::rest(at(motion(0.31)), segment, false, &motion(0.31));
        for ms in [16., 100., 300.] {
            let (mut worst, mut before) = (0f32, 0f32);
            play(ms, 5., Some(oculum_stage::phases::Cycle { period, rate: 30. }), false, |_, t, _| {
                worst = worst.max(far(living::place(sent, segment, false, &motion(t)), at(motion(t))));
                before = before.max(far(at(motion(0.31)), at(motion(t))));
            });
            println!("{name}, {ms} ms: at most {worst:.2} points beside it; before {before:.1}");
            assert!(worst < 0.5, "{name}: {worst}");
            assert!(before > 3., "{name}: it has to move for this test, {before}");
        }
    }
}

const PLAN: oculum_stage::plan::View = oculum_stage::plan::View {
    key: 0,
    camera: 0,
    kind: 1,
    full: 1e6,
    kept: 1e6,
    clock: oculum_stage::plan::Clock { t: 0., at: 0., playing: true, end: None },
    cycle: None,
    still: None,
    subject: 1,
    hand: false,
    least: 8e5,
    rate: 30.,
    finish: 1500.,
    live: 10.,
    single: true,
    busy: false,
    samples: 1,
    memory: 256e6,
};
