//! Where marked blood is. A cell keeps its place in the line: a fixed amount
//! of blood separates it from its neighbours. It moves only because blood passes the valves. It therefore cannot cross a
//! closed valve, and the picture repeats exactly after every beat.

use crate::heart::{CardiacState, Chamber, HeartSide, Valve};

/// Stretch of the route through one side of the heart.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Place {
    /// Caval veins on the right, pulmonary veins on the left.
    Vein,
    Atrium,
    Ventricle,
    /// Pulmonary trunk on the right, aorta on the left.
    Artery,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BloodCell {
    /// Stable number: the same cell keeps it for its whole journey.
    pub id: i64,
    pub place: Place,
    /// Share of the blood in this stretch that is behind the cell, 0 at its entry and 1 at its exit.
    pub along: f64,
}

impl BloodCell {
    /// Share of the drawn path the cell has covered in this stretch. Chambers are narrow at their
    /// valves and wide in the middle, so blood is fastest where it passes a valve.
    pub fn travel(&self) -> f64 {
        let f = self.along;
        match self.place {
            Place::Atrium | Place::Ventricle => ((3.0 * f - 4.5) * f + 2.5) * f,
            Place::Vein | Place::Artery => f,
        }
    }
}

/// Offset of the line, in cells. With this one, no cell comes to rest inside a closing valve.
const OFFSET: f64 = 0.2;

/// Cells spread evenly through the blood of one side.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BloodRoute {
    /// Cells per stroke volume. A whole number, so that each beat ends on the pattern it began with.
    pub per_stroke: u32,
    /// Blood shown in the vein and in the artery, ml.
    pub vein_ml: f64,
    pub artery_ml: f64,
}

impl BloodRoute {
    pub const HEART: Self = Self { per_stroke: 4, vein_ml: 70.0, artery_ml: 90.0 };

    /// Distance between cells along the line, ml.
    pub fn spacing_ml(&self, state: &CardiacState) -> f64 {
        state.stroke_ml() / f64::from(self.per_stroke)
    }

    /// How far the line has moved through the inlet valve, in cells, within one beat: the cells at
    /// `(fract(shift) + j) × spacing` beyond the valve, for whole `j`, are those of [`Self::cells`].
    pub fn shift(&self, state: &CardiacState, side: HeartSide) -> f64 {
        (state.passed(inlet(side)) / self.spacing_ml(state) - OFFSET).rem_euclid(f64::from(self.per_stroke))
    }

    /// Every visible cell of a side, from the artery back to the vein.
    pub fn cells(&self, state: &CardiacState, side: HeartSide) -> Vec<BloodCell> {
        let (atrium, ventricle) = match side {
            HeartSide::Right => (Chamber::RightAtrium, Chamber::RightVentricle),
            HeartSide::Left => (Chamber::LeftAtrium, Chamber::LeftVentricle),
        };
        let (atrium, ventricle) = (state.volume(atrium), state.volume(ventricle));
        let spacing = self.spacing_ml(state);
        let passed = state.passed(inlet(side));
        let first = ((passed - ventricle - self.artery_ml) / spacing - OFFSET).ceil() as i64;
        let last = ((passed + atrium + self.vein_ml) / spacing - OFFSET).floor() as i64;
        (first..=last)
            .map(|id| {
                // Blood between the cell and the inlet valve: positive once it has passed.
                let queue = passed - (id as f64 + OFFSET) * spacing;
                let (place, along) = if queue >= ventricle {
                    (Place::Artery, (queue - ventricle) / self.artery_ml)
                } else if queue >= 0.0 {
                    (Place::Ventricle, queue / ventricle)
                } else if -queue <= atrium {
                    (Place::Atrium, 1.0 + queue / atrium)
                } else {
                    (Place::Vein, 1.0 + (queue + atrium) / self.vein_ml)
                };
                BloodCell { id, place, along }
            })
            .collect()
    }
}

fn inlet(side: HeartSide) -> Valve {
    match side {
        HeartSide::Right => Valve::Tricuspid,
        HeartSide::Left => Valve::Mitral,
    }
}
