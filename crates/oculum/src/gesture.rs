//! Turns a continuous pinch into the discrete zoom levels of the slice viewers.
use rune::{El, GesturePhase, MagnifyEvent, Tx, WheelEvent};

/// Gives the root the wheel gesture sink Rune looks for when deciding whether
/// two fingers form a gesture. Without it, a press on an overlay control (label,
/// marker, phone button) that drifts before the second finger lands can survive
/// the pinch and fire on release. The handler declines every wheel, so scrolling
/// and the atlas stage above it are unchanged.
pub fn guard(el: El) -> El {
    el.on_wheel(|_: &mut crate::state::AppState, _: WheelEvent, _: &mut Tx| false)
}

/// Whole zoom steps of `ratio` reached by a pinch, keeping the remainder in
/// `carry` so slow pinches still step and fast ones never skip levels.
pub fn zoom_steps(carry: &mut f32, e: &MagnifyEvent, ratio: f32) -> i8 {
    if e.phase == GesturePhase::Began {
        *carry = 0.;
    }
    if e.delta.is_finite() {
        *carry += (1. + e.delta).max(0.01).ln();
    }
    let step = ratio.ln();
    // Ctrl + wheel notches scale by exactly one ratio; allow for rounding.
    let q = *carry / step;
    let n = q.signum() * (q.abs() + 1e-3).floor();
    *carry -= n * step;
    if e.phase == GesturePhase::Ended {
        *carry = 0.;
    }
    n.clamp(-8., 8.) as i8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pinch_steps_carry_the_remainder() {
        let mut carry = 0.;
        let at = |delta, phase| MagnifyEvent::new(delta).phase(phase);
        assert_eq!(zoom_steps(&mut carry, &at(0., GesturePhase::Began), 1.2), 0);
        // Three small spreads add up to one 20 % step.
        let small = 1.2f32.powf(1. / 3.) - 1.;
        assert_eq!(zoom_steps(&mut carry, &at(small, GesturePhase::Moved), 1.2), 0);
        assert_eq!(zoom_steps(&mut carry, &at(small, GesturePhase::Moved), 1.2), 0);
        assert_eq!(zoom_steps(&mut carry, &at(small, GesturePhase::Moved), 1.2), 1);
        // Pinching in by two ratios at once steps back twice.
        assert_eq!(zoom_steps(&mut carry, &at(1. / 1.44 - 1., GesturePhase::Moved), 1.2), -2);
        // A notched Ctrl + wheel is exactly one level.
        let mut carry = 0.;
        assert_eq!(zoom_steps(&mut carry, &MagnifyEvent::new(0.2), 1.2), 1);
        assert_eq!(zoom_steps(&mut carry, &MagnifyEvent::new(1. / 1.2 - 1.), 1.2), -1);
    }
}
