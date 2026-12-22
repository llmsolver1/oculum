use super::*;
use crate::state::AppState;

/// Writes rendered canvases as PPM for a look by eye:
/// `OCULUM_RASTER_DIR=/tmp/x cargo test -p oculum raster -- --ignored`.
fn dump(name: &str, cv: &Canvas) {
    let Ok(dir) = std::env::var("OCULUM_RASTER_DIR") else { return };
    let mut out = format!("P6\n{} {}\n255\n", cv.w, cv.h).into_bytes();
    out.extend(cv.px.chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(std::path::Path::new(&dir).join(format!("{name}.ppm")), out).unwrap();
}

fn eye(axial: f64, accommodation: f32) -> AppState {
    let mut s = AppState::new();
    s.set_axial_length(axial);
    s.set_accommodation(accommodation);
    s
}

/// Mean absolute luminance step between neighbouring pixels.
fn sharpness(cv: &Canvas) -> f64 {
    let steps = cv.px.chunks_exact(4 * cv.w as usize).flat_map(|row| {
        row.chunks_exact(4).zip(row.chunks_exact(4).skip(1)).map(|(a, b)| f64::from(a[1].abs_diff(b[1])))
    });
    steps.sum::<f64>() / (cv.px.len() / 4) as f64
}

fn preview(s: &AppState) -> Canvas {
    render_blur_preview(&s.caches.optics_snellen, &s.optics_eval())
}

/// MATH-6: at 24.5 mm the badge said myopic and the diagram "FOCUS ON RETINA · EMMETROPIC".
#[test]
fn ray_diagram_and_badge_give_one_verdict() {
    for step in 0..=120 {
        let mm = 21.0 + f64::from(step) * 0.05;
        let ev = eye(mm, 0.0).optics_eval();
        let caption = focus_caption(&ev);
        let side = match ev.classification.label() {
            "myopic" => "FOCUS IN FRONT OF RETINA · MYOPIC",
            "hyperopic" => "FOCUS BEHIND RETINA · HYPEROPIC",
            _ => "FOCUS ON RETINA · EMMETROPIC",
        };
        assert_eq!(caption, side, "{mm} mm");
    }
    // MATH-1: full accommodation read "on retina" beside 20/800.
    let near = eye(24.0, 1.0);
    assert_eq!(focus_caption(&near.optics_eval()), "FOCUS IN FRONT OF RETINA · ACCOMMODATING 9.5 D");
    assert!(near.optics_trace().defocus_mm > 2.0);
}

/// MATH-20: every blur past 2.4 D looked the same.
#[test]
fn blur_preview_keeps_growing_with_defocus() {
    let sharp: Vec<f64> = [24.0, 24.4, 25.0, 26.0, 27.0].map(|mm| sharpness(&preview(&eye(mm, 0.0)))).to_vec();
    assert!(sharp.windows(2).all(|w| w[1] < 0.9 * w[0]), "{sharp:?}");
    // Two box passes spread light like the disc they stand for (variance diameter² / 16).
    let r = blur_box_radius(100.0);
    let variance = |r: f64| (r * r + r) / 3.0;
    let disc = (100.0 * CHART_PX_PER_ARCMIN).powi(2) / 16.0;
    assert!((variance(r) + variance(0.75 * r) - disc).abs() < 0.05 * disc);
}
