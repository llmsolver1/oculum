//! Which model of each part a picture is drawn from: the coarsest whose outline is right on the
//! screen, as long as the picture has not more triangles than the device should draw. It depends on
//! the view alone, not on the size of a picture that is on its way or on how long it is kept.

/// Pixels that an outline may be off.
pub const OUTLINE: f32 = 0.7;
/// Triangles in view, for an integrated graphics chip.
pub const TRIANGLES: u32 = 400_000;

/// Pixels for a metre. In steps, so that a slow zoom does not change the models all the time.
pub fn scale(rows: f32, half: f32) -> f32 {
    let scale = rows / (2. * half.max(1e-4));
    ((scale.log2() * 4.).ceil() / 4.).exp2()
}
/// Whether a model that is off by `error` metres is good enough.
pub fn enough(error: f32, scale: f32) -> bool {
    error * scale <= OUTLINE
}

/// The part of the body that is in the picture.
#[derive(Clone, Copy, Debug)]
pub struct Shot {
    /// The view of the body: middle and half height in metres, yaw, pitch, shift.
    pub pose: [f32; 8],
    pub aspect: f32,
    /// Pixels of the finished picture from top to bottom.
    pub rows: f32,
    /// Metres that breathing, sway or a movement may carry a part.
    pub moves: f32,
}
impl Shot {
    pub fn scale(&self) -> f32 {
        scale(self.rows, self.pose[3])
    }
    pub fn sees(&self, [lo, hi]: [[f32; 3]; 2]) -> bool {
        let [cx, cy, cz, half, yaw, pitch, x, y] = self.pose;
        let middle: [f32; 3] = std::array::from_fn(|k| 0.5 * (lo[k] + hi[k]) - [cx, cy, cz][k]);
        let size: [f32; 3] = std::array::from_fn(|k| 0.5 * (hi[k] - lo[k]));
        let ((s, c), (q, p)) = (yaw.sin_cos(), pitch.sin_cos());
        // The rows of `rotate` in model.wgsl.
        [([c, 0., -s], x, self.aspect), ([-q * s, p, -q * c], y, 1.)].into_iter().all(|(row, shift, wide)| {
            let at: f32 = (0..3).map(|k| row[k] * middle[k]).sum::<f32>() + shift * half * wide;
            let reach: f32 = (0..3).map(|k| (row[k] * size[k]).abs()).sum();
            at.abs() - reach - self.moves < half * wide
        })
    }
}

/// One model of a part that is there.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Model {
    /// Where it is, for the caller.
    pub slot: u8,
    pub triangles: u32,
    /// Metres that its outline may be off.
    pub error: f32,
}

/// For each part the slot of the model to draw, `None` for a part that is not in the picture.
/// `parts`: the models that are there, for the parts in the picture. Also the pixels that the
/// outlines are off at most by this choice: more than `OUTLINE` if the budget asked for it.
pub fn choose(parts: &[Vec<Model>], scale: f32, budget: u32) -> (Vec<Option<u8>>, f32) {
    let pick = |models: &[Model], pixels: f32| {
        let fits = models.iter().filter(|m| m.error * scale <= pixels).min_by_key(|m| m.triangles);
        fits.or_else(|| models.iter().min_by(|a, b| a.error.total_cmp(&b.error))).copied()
    };
    let total = |pixels: f32| parts.iter().filter_map(|p| pick(p, pixels)).map(|m| u64::from(m.triangles)).sum::<u64>();
    let mut pixels = OUTLINE;
    if total(pixels) > u64::from(budget) {
        // The least error that fits. It is one of those that a model has.
        let mut errors: Vec<f32> = parts.iter().flatten().map(|m| m.error * scale).filter(|e| *e > OUTLINE).collect();
        errors.sort_unstable_by(f32::total_cmp);
        errors.dedup();
        let at = errors.partition_point(|&e| total(e) > u64::from(budget));
        pixels = errors.get(at).or(errors.last()).copied().unwrap_or(pixels);
    }
    let chosen: Vec<Option<Model>> = parts.iter().map(|p| pick(p, pixels)).collect();
    let off = chosen.iter().flatten().map(|m| m.error * scale).fold(0., f32::max);
    (chosen.into_iter().map(|m| m.map(|m| m.slot)).collect(), off)
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn model(slot: u8, triangles: u32, error: f32) -> Model {
        Model { slot, triangles, error }
    }
    fn body(n: usize) -> Vec<Vec<Model>> {
        vec![vec![model(62, 100, 1.1e-3), model(50, 400, 0.4e-3), model(16, 3_000, 0.12e-3)]; n]
    }

    #[test]
    fn the_coarsest_model_with_a_right_outline_is_drawn() {
        for (scale, slot) in [(500., 62), (880., 50), (1_700., 50), (3_000., 16), (20_000., 16)] {
            assert_eq!(choose(&body(10), scale, TRIANGLES).0, vec![Some(slot); 10], "{scale}");
        }
        assert_eq!(choose(&[vec![]], 880., TRIANGLES).0, [None]);
        // What is not there yet is not waited for.
        assert_eq!(choose(&[vec![model(62, 100, 1.1e-3)]], 9_000., TRIANGLES).0, [Some(62)]);
    }

    #[test]
    fn the_budget_holds_and_gives_up_as_little_as_possible() {
        let (slots, off) = choose(&body(500), 3_000., TRIANGLES);
        assert_eq!(slots, vec![Some(50); 500], "1.5 million triangles would be right");
        assert!((off - 1.2).abs() < 1e-3);
        let (slots, off) = choose(&body(5_000), 3_000., TRIANGLES);
        assert!(slots.iter().all(|s| *s == Some(62)) && off > 3.);
        // Parts of which only one model is there do not keep the others from fitting.
        let mut some = body(100);
        some.push(vec![model(7, 390_000, 0.01e-3)]);
        let (slots, _) = choose(&some, 3_000., TRIANGLES);
        assert_eq!((slots[0], slots[100]), (Some(62), Some(7)));
    }

    #[test]
    fn a_part_beside_the_picture_is_left_out() {
        let shot = Shot { pose: [0., 1.3, 0., 0.1, 0., 0., 0., 0.], aspect: 1.6, rows: 1_800., moves: 0.01 };
        let at = |x: f32, y: f32, z: f32| [[x - 0.01, y - 0.01, z - 0.01], [x + 0.01, y + 0.01, z + 0.01]];
        assert!(shot.sees(at(0.17, 1.39, 0.)) && !shot.sees(at(0.19, 1.3, 0.)) && !shot.sees(at(0., 1.43, 0.)));
        // From the side, front and back are left and right.
        let side = Shot { pose: [0., 1.3, 0., 0.1, std::f32::consts::FRAC_PI_2, 0., 0., 0.], ..shot };
        assert!(side.sees(at(0.5, 1.3, 0.)) && !side.sees(at(0., 1.3, 0.3)));
        let moved = Shot { pose: [0., 1.3, 0., 0.1, 0., 0., -1., 0.], ..shot };
        assert!(moved.sees(at(0.3, 1.3, 0.)) && !moved.sees(at(-0.1, 1.3, 0.)));
        assert!((9_000. ..10_800.).contains(&shot.scale()));
    }
}
