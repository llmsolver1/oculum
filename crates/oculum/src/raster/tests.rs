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

/// MATH-14: the grid grew and shrank with the field of view, so one square was 0.75° or 4.5° wide
/// and a scotoma covered another part of it at every setting.
#[test]
fn a_square_of_the_grid_is_one_degree_at_every_field_of_view() {
    let size = 2 * SCENE_W;
    let base = render_scene_base(VisionScene::Amsler);
    // A row through the middle of a line of squares, clear of the lettering.
    let y = size / 2 + size * 85 / 100 / 40;
    let dark: Vec<usize> = (0..size).filter(|x| base[4 * (y * size + x)] < 110).collect();
    let (first, last) = (dark[0] as f32, dark[dark.len() - 1] as f32);
    let degrees = (last - first) / size as f32 * 2.0 * VisionScene::Amsler.half_width_deg();
    assert!((degrees - 20.0).abs() < 0.15, "20 squares span {degrees}°");
    // The shader turns a point of the window into degrees first, and only then into the picture.
    let shader = include_str!("../vision.wgsl");
    assert!(shader.contains("var deg = (in.uv - 0.5) * 2.0 * rune_param(0u);"));
    assert!(shader.contains("let at = deg / (2.0 * rune_param(1u)) + 0.5;"));
    // Every picture is seen whole when it is chosen.
    for scene in VisionScene::ALL {
        let fov = scene.default_fov() as f32;
        assert!((1.0..=1.5).contains(&(fov / scene.half_width_deg())), "{}", scene.label());
    }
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

/// Colour of a field point in a panel of the flash view.
fn flash_pixel(cv: &Canvas, mechanism: &str, panel: usize, x_deg: f32, y_deg: f32) -> [u8; 3] {
    let scale = (PANEL_W - 6.0) / (2.0 * flash_half_width(mechanism));
    let x = (PANEL_X[panel] + PANEL_W * 0.5 + x_deg * scale) * 2.0;
    let y = (PANEL_TOP + PANEL_H * 0.5 - y_deg * scale) * 2.0;
    let i = ((y as i32 * cv.w + x as i32) * 4) as usize;
    [cv.px[i], cv.px[i + 1], cv.px[i + 2]]
}

/// MATH-12: the aura was a straight edge that slowed down and never recovered behind.
#[test]
fn the_flash_view_shows_the_engine_s_aura() {
    let mech = oculum_core::flash_mechanisms().iter().position(|m| m.id == "cortical-csd").unwrap();
    let dark = |t: f32, panel: usize, x: f32| {
        let p = flash_pixel(&render_flash_view(mech, t), "cortical-csd", panel, x, 9.0);
        u32::from(p[0]) + u32::from(p[1]) + u32::from(p[2]) < 330
    };
    // Leading dark point on the right side, in half-degree steps.
    let edge = |t: f32| {
        let cv = render_flash_view(mech, t);
        (0..110).map(|i| 1.0 + i as f32 * 0.5).filter(|&x| {
            let p = flash_pixel(&cv, "cortical-csd", 0, x, 9.0);
            u32::from(p[0]) + u32::from(p[1]) + u32::from(p[2]) < 330
        }).fold(0.0_f32, f32::max)
    };
    let [a, b, c] = [0.30, 0.42, 0.54].map(edge);
    assert!(b - a > 2.0 && c - b > 1.5 * (b - a), "the border accelerates: {a} {b} {c}");
    for panel in [0, 1] {
        assert!(dark(0.45, panel, 11.0) && !dark(0.45, panel, -11.0), "same half in both eyes");
    }
    assert!(!dark(0.95, 0, 11.0) && !dark(0.95, 0, 40.0), "vision returns");
}

#[test]
fn the_flash_view_shows_the_engine_s_spasm_in_one_eye() {
    let at = |t: f32, panel| {
        let p = flash_pixel(&render_flash_view(0, t), "vasospasm", panel, 7.5, 3.6);
        u32::from(p[0]) + u32::from(p[1]) + u32::from(p[2])
    };
    assert!(at(0.4, 0) < 200 && at(0.0, 0) > 500 && at(0.4, 1) > 500);
}

#[test]
#[ignore = "writes images for a look by eye"]
fn dump_optics() {
    for (mech, info) in oculum_core::flash_mechanisms().iter().enumerate() {
        for t in [0.1, 0.35, 0.6, 0.9] {
            dump(&format!("flash-{}-{:.0}", info.id, t * 100.0), &render_flash_view(mech, t));
            dump(&format!("circuit-{}-{:.0}", info.id, t * 100.0), &render_flash_circuit(mech, t));
        }
    }
    for (name, mm, acc) in [("emmetrope", 24.0, 0.0), ("myope", 25.3, 0.0), ("hyperope", 22.6, 0.0), ("near", 24.0, 1.0)] {
        let s = eye(mm, acc);
        dump(&format!("optics-{name}"), &render_optics_diagram(&s.optics_trace(), &s.optics_eval()));
        dump(&format!("blur-{name}"), &preview(&s));
    }
}
