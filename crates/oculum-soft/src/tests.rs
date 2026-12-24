use super::*;

/// A ball of radius `r` around `c`: triangles that face outwards.
fn ball(c: V3, r: f32) -> Pack {
    let (n, m) = (24usize, 48usize);
    let (mut data, mut table) = (vec![], vec![]);
    for i in 0..=n {
        for j in 0..=m {
            let ((s, t), (u, v)) = ((std::f32::consts::PI * i as f32 / n as f32).sin_cos(), (std::f32::consts::TAU * j as f32 / m as f32).sin_cos());
            let d = [s * v, t, s * u];
            for k in 0..3 {
                data.extend((c[k] + r * d[k]).to_le_bytes());
            }
            for v in [d[0], d[1], d[2], 0.] {
                data.extend(((v * 32767.) as i16).to_le_bytes());
            }
            data.extend(1u32.to_le_bytes());
        }
    }
    let vertices = data.len();
    for i in 0..n {
        for j in 0..m {
            let at = |i: usize, j: usize| (i * (m + 1) + j) as u32;
            table.extend([at(i, j), at(i, j + 1), at(i + 1, j), at(i, j + 1), at(i + 1, j + 1), at(i + 1, j)]);
        }
    }
    data.extend(table.iter().flat_map(|v| v.to_le_bytes()));
    let layout = Layout { vertices: 0..vertices, indices: vertices..data.len(), draws: vec![(1, 0..table.len() as u32)] };
    Pack { data, layout }
}
fn job(words: &[u32]) -> Job {
    let mut view = [0.; 24];
    (view[3], view[6], view[9], view[10], view[15]) = (1., 1., 0., 0., 1.);
    let mut colors = vec![0];
    colors.extend(words);
    colors.resize(words.len() + 1, 0);
    let n = colors.len();
    colors.resize(n * 2, 1f32.to_bits());
    Job { size: [200, 200], view, mood: [0.; 4], slope: [0.; 3], colors, dimmed: vec![], vignette: 0., contrast: [0.; 4], irises: vec![], cutout: false, veil: false, shift: [0.; 2], sample: 1 }
}
fn draw(job: Job, packs: &[Pack]) -> Painter {
    let spans = packs.iter().enumerate().map(|(i, p)| Span { pack: i, part: i + 1, indices: p.layout.draws[0].1.clone() }).collect();
    let mut p = Painter::new(job, spans);
    while p.step(|i| packs.get(i), || true) < 1. {}
    p
}
fn at(p: &Painter, x: usize, y: usize) -> (u32, V3) {
    let i = y * p.job.size[0] + x;
    (p.solid[i].id, [0, 1, 2].map(|k| f32::from(p.rgba[i * 4 + k]) / 255.))
}

#[test]
fn a_ball_is_round_lit_from_the_upper_left_and_covers_what_is_behind() {
    let packs = [ball([0.; 3], 0.5), ball([0.2, 0., -0.8], 0.4)];
    let p = draw(job(&[0xe8996e, 0x397fea]), &packs);
    let count = p.solid.iter().filter(|t| t.id == 1).count() as f32;
    assert!((count / (std::f32::consts::PI * 2500.) - 1.).abs() < 0.03, "{count} pixels");
    assert_eq!((at(&p, 100, 100).0, at(&p, 155, 100).0, at(&p, 5, 5).0), (1, 2, 0));
    let light = |x, y| at(&p, x, y).1.iter().sum::<f32>();
    assert!(light(80, 75) > 1.5 * light(128, 135), "{} {}", light(80, 75), light(128, 135));
    // The grid for taps says the same.
    let ids = p.ids([20, 20]);
    assert_eq!((ids[10 * 20 + 10], ids[0]), (1, 0));
}

#[test]
fn a_cut_shows_a_flat_face_and_keeps_the_other_half() {
    let packs = [ball([0.; 3], 0.5)];
    // Cut in front of the middle, seen from the front: what lies in front of 0.1 is gone.
    let mut j = job(&[0xe8996e | SECTION]);
    (j.view[8], j.view[7]) = (3., 0.1);
    let p = draw(j, &packs);
    assert_eq!((p.solid[100 * 200 + 100].id, p.solid[100 * 200 + 100].n), (1, FLAT));
    let (_, middle) = at(&p, 100, 100);
    let (_, off) = at(&p, 120, 90);
    assert!(middle.iter().zip(off).all(|(a, b)| (a - b).abs() < 0.02), "the face is even: {middle:?} {off:?}");
    // Seen from behind the outside is there, and no face.
    let mut j = job(&[0xe8996e | SECTION]);
    (j.view[8], j.view[7], j.view[4]) = (3., 0.1, std::f32::consts::PI);
    let p = draw(j, &packs);
    assert!(p.solid[100 * 200 + 100].id == 1 && p.solid[100 * 200 + 100].n != FLAT);
}

#[test]
fn context_lies_behind_and_shines_through_nothing() {
    let packs = [ball([0.; 3], 0.8), ball([0.; 3], 0.3)];
    let p = draw(job(&[GHOST | SHELL, 0xe54940]), &packs);
    assert_eq!((at(&p, 100, 100).0, at(&p, 100, 40).0), (2, 0), "context cannot be tapped");
    let none = draw(job(&[0, 0xe54940]), &packs);
    assert_ne!(at(&p, 100, 40).1, at(&none, 100, 40).1, "but it is there");
    assert_eq!(at(&p, 100, 100).1, at(&none, 100, 100).1);
}

#[test]
fn samples_smooth_an_edge_and_opacity_becomes_a_share() {
    let packs = [ball([0.; 3], 0.5)];
    let mut sum = vec![];
    for sample in 1..=4 {
        let mut j = job(&[0xffffff]);
        j.colors[3] = 0.5f32.to_bits();
        j.sample = sample;
        blend(&mut sum, &draw(j, &packs).rgba, sample);
    }
    let back = draw(job(&[0]), &packs);
    let full = draw(job(&[0xffffff]), &packs);
    let mean = |v: &[u8]| (90..110).flat_map(|y| (90..110).map(move |x| (y * 200 + x) * 4)).map(|i| f32::from(v[i])).sum::<f32>() / 400.;
    let share = (mean(&sum) - mean(&back.rgba)) / (mean(&full.rgba) - mean(&back.rgba));
    assert!((share - 0.5).abs() < 0.06, "{share}");
}

#[test]
fn it_stops_when_asked_and_goes_on() {
    let packs = [ball([0.; 3], 0.5)];
    let spans = vec![Span { pack: 0, part: 1, indices: packs[0].layout.draws[0].1.clone() }];
    let mut p = Painter::new(job(&[0xe8996e]), spans);
    let (mut steps, mut last) = (0, -1.);
    loop {
        let share = p.step(|i| packs.get(i), || true);
        assert!(share >= last);
        (steps, last) = (steps + 1, share);
        if share >= 1. {
            break;
        }
    }
    assert!(steps > 10, "{steps}");
    assert_eq!(p.rgba, draw(job(&[0xe8996e]), &packs).rgba);
    // Parts that are gone or damaged are left out.
    let mut p = Painter::new(job(&[1]), vec![Span { pack: 7, part: 1, indices: 0..3 }, Span { pack: 0, part: 1, indices: 0..u32::MAX / 3 * 3 }]);
    p.step(|i| packs.get(i), || false);
}
