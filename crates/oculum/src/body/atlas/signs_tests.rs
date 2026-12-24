use super::*;

const STAGE: Rect = [260., 80., 1000., 720.];
const ROOM: Room = Room { bounds: STAGE, corner: [780., 676., 1000., 900.] };

fn wants(n: usize) -> Vec<Want> {
    // Points spread over an upright subject, as on a skeleton.
    (0..n)
        .map(|i| {
            let (a, r) = (i as f32 * 2.4, 20. + 130. * ((i * 7) % n) as f32 / n as f32);
            let lines = lines(&"Superior articular process of vertebra"[..14 + (i * 5) % 24], 150.);
            Want { at: [630. + r * a.cos(), 110. + 580. * (i as f32 + 0.5) / n as f32], size: text_size(&lines), now: None, hold: None }
        })
        .collect()
}
fn placed(w: &[Want], page: &[(usize, Point)]) -> Vec<Placed> {
    page.iter().map(|&(i, offset)| Placed { at: w[i].at, offset, size: w[i].size }).collect()
}

/// The owner's wish in numbers: short lines, most of them level, nothing over anything.
#[test]
fn labels_hang_near_their_points_on_short_level_lines() {
    for n in [6, 24, 60] {
        let w = wants(n);
        let pages = place(&w, &ROOM, 630., 14);
        let all: Vec<(usize, Point)> = pages.iter().flatten().copied().collect();
        assert_eq!(all.len(), n, "everything has a place on some page");
        let level = all.iter().filter(|(_, o)| slope(*o) <= 15.).count();
        assert!(level * 5 >= all.len() * 4, "{level} of {} are level", all.len());
        for page in &pages {
            assert!(page.len() <= 14);
            let page = placed(&w, page);
            for (k, a) in page.iter().enumerate() {
                assert!((24. ..=LONGEST).contains(&length(a.offset)), "{}", length(a.offset));
                let r = text_rect(a.at, a.offset, a.size);
                assert!(r[0] >= STAGE[0] && r[1] >= STAGE[1] && r[2] <= STAGE[2] && r[3] <= STAGE[3] && !overlap(r, ROOM.corner));
                // The text is on its point's side of the subject.
                assert!((a.at[0] - 630.) * (r[0] + r[2] - 1260.) >= 0.);
                assert!(page[..k].iter().all(|b| !conflict(a, b)));
            }
        }
    }
}

#[test]
fn a_line_ends_level_at_its_text() {
    for offset in [[60., 0.], [-60., 22.], [30., -36.], [86., 8.]] {
        let [a, b, c] = line([100., 100.], offset);
        assert_eq!((a, c), ([100., 100.], [100. + offset[0], 100. + offset[1]]));
        assert!(b[1] == c[1] && (c[0] - b[0]).abs() >= LEVEL - 0.01, "{offset:?}: {b:?}");
        assert!((b[0] - a[0]) * offset[0] >= 0., "it does not turn back");
    }
}

/// Labels that have a place keep it, although a new one might be a little better.
#[test]
fn placing_again_moves_only_what_is_in_the_way() {
    let mut w = wants(12);
    let first = place(&w, &ROOM, 630., 14);
    for &(i, o) in first.iter().flatten() {
        w[i].now = Some(o);
    }
    let again = place(&w, &ROOM, 630., 14);
    assert_eq!(first, again);
    // Two on the same side come close together: one gives way, the rest stays.
    let right: Vec<usize> = (0..12).filter(|&i| w[i].now.unwrap()[0] > 0. && w[i].at[0] > 660.).collect();
    let (a, b) = (right[0], right[1]);
    w[a].at = [w[b].at[0] + 14., w[b].at[1] + 2.];
    let after = place(&w, &ROOM, 630., 14);
    let of = |pages: &[Vec<(usize, Point)>], i: usize| pages.iter().flatten().find(|l| l.0 == i).map(|l| l.1);
    let moved: Vec<usize> = (0..12).filter(|&i| of(&first, i) != of(&after, i)).collect();
    assert!((1..=3).contains(&moved.len()) && moved.iter().any(|i| [a, b].contains(i)), "{moved:?}");
}

#[test]
fn a_label_fades_and_glides_calmly() {
    let mut fade = Fade::hidden();
    assert_eq!(fade.at(5.), 0.);
    fade.turn(true, 1000.);
    let (mut last, mut t) = (0., 1000.);
    while fade.runs(t) {
        t += 16.;
        let now = fade.at(t);
        assert!(now >= last && now - last < 0.25, "{last} to {now}");
        last = now;
        // It turns round half way without a jump.
        if last > 0.5 {
            let mut back = fade;
            back.turn(false, t);
            assert!((back.at(t) - last).abs() < 1e-5);
        }
    }
    assert_eq!(last, 1.);
    let mut glide = Glide::still([60., 0.]);
    assert!(glide.turn([74., -22.], 0.));
    let mut before = glide.at(0.);
    for i in 1..=30 {
        let at = glide.at(i as f64 * 16.);
        assert!((at[0] - before[0]).hypot(at[1] - before[1]) < 4.);
        before = at;
    }
    assert_eq!(before, [74., -22.]);
    assert!(!glide.turn([-60., 0.], 900.), "to the other side it fades instead");
}

#[test]
fn a_track_repeats_and_knows_when_a_point_is_hidden() {
    let mut track = Track::default();
    for i in 0..8 {
        let t = i as f32 * 0.25;
        let mut points = vec![(1, [t, 0., 0.])];
        if i < 4 {
            points.push((2, [9.; 3]));
        }
        track.add(t, points);
    }
    let near = |t: f32, x: f32| assert!((track.at(1, t, Some(2.)).unwrap()[0] - x).abs() < 1e-4, "{t}");
    near(0.6, 0.6);
    near(4.6, 0.6);
    // From the end to the beginning.
    near(1.875, 0.875);
    assert!(track.at(2, 0.5, Some(2.)).is_some() && track.at(2, 1.5, Some(2.)).is_none());
    assert_eq!(track.at(1, 9., None), Some([1.75, 0., 0.]), "a step that has ended");
}

#[test]
fn names_break_between_words_into_even_lines() {
    assert_eq!(lines("Femur", 150.), ["Femur"]);
    assert_eq!(lines("Anterior superior iliac spine", 122.), ["Anterior superior", "iliac spine"]);
    for name in ["Superficial part of masseter muscle of the left side of the head", "Sternocleidomastoideus"] {
        let l = lines(name, 122.);
        assert!(l.len() <= 3 && l.iter().all(|l| l.chars().count() <= 24), "{l:?}");
    }
}

/// The picture of a step that is drawn ahead has its own places, however long nothing was seen.
#[test]
fn a_picture_drawn_ahead_has_its_own_places() {
    let mut track = Track::default();
    track.add(0., vec![(1, [0.; 3])]);
    track.add(1.6, vec![(1, [9.; 3])]);
    for period in [None, Some(8.)] {
        assert_eq!(track.at(1, 1.6, period), Some([9.; 3]));
        assert_eq!(track.at(1, 0.4, period), Some([0.; 3]));
    }
}
