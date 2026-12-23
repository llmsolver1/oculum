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
