use crate::{vector::*, *};

fn knots(points: &[(V3, f32)]) -> Vec<Knot> {
    points.iter().map(|&(at, radius)| Knot { at, radius }).collect()
}
fn arc() -> Line {
    let source: Vec<Knot> = (0..=60)
        .map(|i| {
            let a = i as f32 / 60. * 3.;
            Knot { at: [0.03 * a.cos(), 1.2 + 0.03 * a.sin(), 0.01 * a], radius: 0.005 - 0.001 * a }
        })
        .collect();
    fit(1, &source, Limits::default()).unwrap()
}
const VIEW: View = View { error: 0.35, open: false };
const NEAR: f32 = 10_000.;

fn volume(m: &Mesh) -> f32 {
    m.tris.iter().map(|t| t.map(|i| sub(m.pos[i as usize], [0., 1.2, 0.]))).map(|[a, b, c]| dot(a, cross(b, c)) / 6.).sum()
}
/// Edges that do not have exactly one neighbour the other way round.
fn open_edges(m: &Mesh) -> usize {
    let mut edges = std::collections::HashMap::new();
    for t in &m.tris {
        for k in 0..3 {
            *edges.entry((t[k], t[(k + 1) % 3])).or_insert(0) += 1;
        }
    }
    edges.iter().filter(|((a, b), n)| **n != 1 || edges.get(&(*b, *a)) != Some(&1)).count()
}

#[test]
fn few_knots_follow_the_source_without_a_kink() {
    let line = arc();
    assert!(line.knots.len() < 12, "{}", line.knots.len());
    for p in line.sample(20) {
        let a = p.at[2] / 0.01;
        let source = [0.03 * a.cos(), 1.2 + 0.03 * a.sin(), 0.01 * a];
        assert!(dist(p.at, source) < 0.000_2, "{} mm", dist(p.at, source) * 1e3);
        assert!((p.radius - (0.005 - 0.001 * a)).abs() < 0.000_06);
    }
    for w in line.pieces().windows(2) {
        assert!(dot(w[0].place(1.).along, w[1].place(0.).along) > 0.999_99);
    }
}

#[test]
fn a_tube_is_closed_faces_outward_and_is_as_round_as_the_screen_needs() {
    let tree = Tree::new(vec![arc()], |_, _| true);
    let mut last = 0;
    for scale in [500., 2_000., 10_000., 50_000.] {
        let m = make(&tree, VIEW, scale, |_| true, |_| Wall::Artery);
        assert_eq!(open_edges(&m), 0);
        assert!(m.tris.len() > last);
        last = m.tris.len();
        assert_eq!(m.parts, [(1, m.tris.len() as u32)]);
        for (p, n) in m.pos.iter().zip(&m.normal) {
            assert!(p.iter().all(|x| x.is_finite()) && (len(*n) - 1.).abs() < 1e-3);
        }
        // Volume of the source: its cross section along its length.
        let line = tree.lines[0].sample(50);
        let want: f32 = line.windows(2).map(|w| std::f32::consts::PI * (0.5 * (w[0].radius + w[1].radius)).powi(2) * dist(w[0].at, w[1].at)).sum::<f32>()
            + [line[0], line[line.len() - 1]].map(|p| 2. / 3. * std::f32::consts::PI * p.radius.powi(3)).iter().sum::<f32>();
        assert!((volume(&m) / want - 1.).abs() < 0.12, "{} at {scale}", volume(&m) / want);
        if scale == 50_000. {
            assert!((volume(&m) / want - 1.).abs() < 0.01, "{}", volume(&m) / want);
        }
    }
}

#[test]
fn a_branch_grows_softly_out_of_its_vessel() {
    let trunk = Line { part: 1, knots: knots(&[([0., 1.1, 0.], 0.01), ([0., 1.2, 0.], 0.01), ([0., 1.3, 0.], 0.01)]) };
    let branch = Line { part: 2, knots: knots(&[([0.005, 1.2, 0.], 0.003), ([0.03, 1.21, 0.], 0.003), ([0.06, 1.2, 0.], 0.003)]) };
    let gap = Line { part: 3, knots: knots(&[([0.0111, 1.25, 0.], 0.001), ([0.03, 1.25, 0.], 0.001)]) };
    let tree = Tree::new(vec![trunk, branch, gap], |_, _| true);
    assert_eq!(tree.ends[0], [End::Free; 2]);
    assert_eq!(tree.ends[1], [End::Branch(0), End::Free]);
    assert!(matches!(tree.ends[2][0], End::Short(0, d) if (d - 0.001_1).abs() < 1e-5));
    let m = make(&tree, VIEW, NEAR, |_| true, |_| Wall::Artery);
    let own = &m.tris[m.parts[0].1 as usize..m.parts[1].1 as usize];
    let used: Vec<usize> = own.iter().flatten().map(|&i| i as usize).collect();
    let from_axis = |p: V3| (p[0] * p[0] + p[2] * p[2]).sqrt();
    // It reaches the wall all the way round, widened there, and faces as the wall does.
    let at_wall: Vec<usize> = used.iter().copied().filter(|&i| (from_axis(m.pos[i]) - 0.01).abs() < 0.000_15).collect();
    assert!(!at_wall.is_empty());
    let high = at_wall.iter().map(|&i| m.pos[i][1]).fold(0., f32::max) - at_wall.iter().map(|&i| m.pos[i][1]).fold(9., f32::min);
    assert!(high > 0.007_5, "{high}");
    for &i in &at_wall {
        let out = unit([m.pos[i][0], 0., m.pos[i][2]]);
        assert!(dot(out, m.normal[i]) > 0.9, "{:?} {:?}", m.pos[i], m.normal[i]);
    }
    // Nothing of it is left deep inside, and alone it has an end of its own.
    assert!(used.iter().all(|&i| from_axis(m.pos[i]) > 0.005));
    assert_eq!(open_edges(&make(&tree, VIEW, NEAR, |p| p == 2, |_| Wall::Artery)), 0);
}

#[test]
fn a_cut_shows_wall_and_lumen() {
    let tree = Tree::new(vec![arc()], |_, _| true);
    let solid = make(&tree, VIEW, NEAR, |_| true, |_| Wall::Artery);
    let open = make(&tree, View { open: true, ..VIEW }, NEAR, |_| true, |_| Wall::Artery);
    assert_eq!(open_edges(&open), 0);
    // The wall takes 1 - (1 - 1/3)² of a small artery.
    let share = volume(&open) / volume(&solid);
    assert!((0.45..0.65).contains(&share), "{share}");
    assert_eq!(make(&tree, View { open: true, ..VIEW }, NEAR, |_| true, |_| Wall::Solid).tris.len(), solid.tris.len());
    assert!((Wall::Artery.of(0.014_5) - 0.002).abs() < 1e-6 && (Wall::Vein.of(0.003) - 0.000_5).abs() < 1e-6);
}

#[test]
fn stored_lines_come_back_and_damage_is_refused() {
    let lines = vec![arc(), Line { part: 7, ..arc() }];
    let data = codec::pack(&lines);
    let back = codec::unpack(&data).unwrap();
    assert_eq!(back.iter().map(|l| l.part).collect::<Vec<_>>(), [1, 7]);
    for (a, b) in lines.iter().zip(&back) {
        assert_eq!(a.knots.iter().map(|k| codec::round(*k)).collect::<Vec<_>>(), b.knots);
    }
    assert!((0..data.len()).all(|n| codec::unpack(&data[..n]).is_none()));
    assert!(codec::unpack(b"OCT1\xff\xff\xff\xff\x0f").is_none());
}

#[test]
fn a_turn_makes_nothing_again_and_a_zoom_only_what_it_shows() {
    let row = |i: u32| {
        let y = i as f32 * 0.02;
        Line { part: i, knots: knots(&[([0., y, 0.], 0.002), ([0.05, y + 0.005, 0.], 0.002), ([0.1, y, 0.], 0.002)]) }
    };
    let mut store = Store::new(Tree::new((0..50).map(row).collect(), |_, _| true), |_| Wall::Artery);
    let (all, few) = (|_: [V3; 2]| true, |b: [V3; 2]| b[0][1] < 0.1);
    let first = store.draw(VIEW, 1_000., |_| true, all);
    assert_eq!((first.made, first.draws.len()), (50, 50));
    // Another direction, the same size: nothing.
    assert_eq!(store.draw(VIEW, 1_000., |_| true, all).made, 0);
    assert_eq!(store.draw(VIEW, 1_000., |_| true, few).made, 0);
    // Nearer: only the lines in the picture. Then back: nothing.
    let near = store.draw(VIEW, 8_000., |_| true, few);
    assert!(near.made > 0 && near.made < 8 && near.draws.len() == near.made, "{}", near.made);
    assert_eq!(store.draw(VIEW, 1_000., |_| true, all).made, 0);
    // A cut has other tubes.
    assert_eq!(store.draw(View { open: true, ..VIEW }, 1_000., |_| true, few).made, near.made);
    // What each draw names is the tube itself.
    let again = store.draw(VIEW, 1_000., |p| p == 7, all);
    let alone = make(&store.tree, VIEW, store::level(1_000.), |p| p == 7, |_| Wall::Artery);
    assert_eq!((again.draws.len(), again.draws[0].part), (1, 7));
    assert_eq!(again.draws[0].mesh.tris, alone.tris);
    // Memory: the oldest go, never one of the open picture.
    store.trim(0);
    let kept = store.draw(VIEW, 1_000., |p| p == 7, all);
    assert_eq!(kept.made, 0);
    assert!(store.bytes() < 200_000, "{}", store.bytes());
}
