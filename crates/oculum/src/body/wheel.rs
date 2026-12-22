//! One rule for how much a wheel or trackpad gesture zooms, shared by every stage.
use rune::WheelEvent;

/// Magnification asked for by a wheel event: above 1 zooms in. A mouse notch counts as one
/// step, a trackpad by its distance. Sideways movement does not zoom.
pub(super) fn factor(e: &WheelEvent) -> f32 {
    let steps = e.ticks.filter(|v| v.abs() > 0.001).unwrap_or(e.dy * 0.012);
    (0.15 * steps).min(3.).exp()
}
