//! The front of the eye in numbers. Limits are the measured means ± 1 SD of the source named beside
//! them; where a source was read only in its abstract, the limit is wide and says so.

use oculum_optics::front::{self, *};
use oculum_optics::{REFERENCE_AGE, SchematicEye, TraceOptions, trace_fan};

const FULL_D: f64 = 9.5;
/// Radii of the pupil in the app, and what the shader accepts.
const PUPILS: [f64; 7] = [0.9, 1.25, 2.0, 2.75, 3.5, 4.0, 4.4];

fn sweep(from: f64, to: f64, steps: u32) -> impl Iterator<Item = f64> {
    (0..=steps).map(move |i| from + (to - from) * f64::from(i) / f64::from(steps))
}

fn at(d: f64, pupil: f64) -> FrontEye {
    FrontEye::new(d, pupil, REFERENCE_AGE)
}

/// Every state of the two sliders.
fn states() -> impl Iterator<Item = FrontEye> {
    sweep(0.0, FULL_D, 19).flat_map(|d| PUPILS.map(|pupil| at(d, pupil)))
}

/// Volume of the drawn outline by summing discs, not by the formula that made it.
fn summed_volume(lens: &Lens) -> f64 {
    let n = 20_000;
    let step = lens.equator_radius / f64::from(n);
    (0..n)
        .map(|i| (f64::from(i) + 0.5) * step)
        .map(|r| std::f64::consts::TAU * r * (lens.surface_z(r, true) - lens.surface_z(r, false)) * step)
        .sum()
}

/// The ellipsoid grew from 165 to 185 mm³.
#[test]
fn the_lens_keeps_its_volume() {
    let rest = summed_volume(&at(0.0, 2.0).lens);
    // 147 ± 12 mm³, Martinez-Enriquez 2017.
    assert!((135.0..159.0).contains(&rest), "{rest}");
    for d in sweep(0.0, FULL_D, 38) {
        let lens = at(d, 2.0).lens;
        assert!((summed_volume(&lens) / rest - 1.0).abs() < 0.002, "{d} D");
        assert!((lens.volume() / rest - 1.0).abs() < 0.002, "{d} D");
    }
}

#[test]
fn the_relaxed_front_has_measured_sizes() {
    let eye = at(0.0, 2.0);
    // 8.94 ± 0.27 mm wide, Martinez-Enriquez 2017.
    assert!((8.67..9.21).contains(&(2.0 * eye.lens.equator_radius)));
    // Three studies: 2.81 ± 0.38, 3.03 ± 0.35 and 3.37 ± 0.38 mm. It was 4.0 mm.
    assert!((2.8..3.4).contains(&eye.chamber_depth()), "{}", eye.chamber_depth());
    // 11.07 ± 0.47 mm, Khan 2018.
    assert!((10.6..11.54).contains(&(2.0 * eye.ring_radius)));
    // The front of the lens lies 0.39 ± 0.27 mm before the angle, PMC1784115.
    assert!((0.12..0.66).contains(&(eye.lens.apex_z - SCLERAL_SPUR[1])));
    // Spur to spur 11.5 to 11.7 mm.
    assert!((11.4..11.8).contains(&(2.0 * SCLERAL_SPUR[0])));
    // Cornea by zone, PMC4017806: 569, 616 and 698 µm for radii 0–2, 2–3.5 and 3.5–5 mm.
    for (r, micrometres) in [(1.0, 569.0), (2.75, 616.0), (4.25, 698.0)] {
        let slope = (eye.cornea_z(r - 0.01, true) - eye.cornea_z(r + 0.01, true)) / 0.02;
        let thickness = 1000.0 * (eye.cornea_z(r, true) - eye.cornea_z(r, false)) / slope.hypot(1.0);
        assert!((thickness / micrometres - 1.0).abs() < 0.08, "{r} mm: {thickness}");
    }
}

/// Before, the slider moved the lens alone, and only its thickness.
#[test]
fn accommodation_moves_all_four_parts_at_measured_rates() {
    let (rest, near) = (at(0.0, 2.0), at(FULL_D, 2.0));
    let rate = |of: fn(&FrontEye) -> f64| (of(&near) - of(&rest)) / FULL_D;
    // Table 4 of Khan 2018: 13 in-vivo studies of thickness, 9 of width, 6 of the ring.
    assert!((0.04..0.08).contains(&rate(|e| e.lens.thickness)));
    assert!((-0.14..-0.05).contains(&rate(|e| 2.0 * e.lens.equator_radius)));
    assert!((-0.11..-0.07).contains(&rate(|e| 2.0 * e.ring_radius)));
    // −0.039 mm, Martinez-Enriquez 2017; −0.036 mm at 30 years, Dubbelman 2005.
    assert!((-0.045..-0.030).contains(&rate(|e| e.chamber_depth())));
    let mut last = rest;
    for d in sweep(0.25, FULL_D, 37) {
        let eye = at(d, 2.0);
        assert!(eye.lens.equator_radius < last.lens.equator_radius && eye.lens.thickness > last.lens.thickness, "{d} D");
        assert!(eye.lens.front_radius < last.lens.front_radius && eye.lens.back_radius < last.lens.back_radius);
        assert!(eye.chamber_depth() < last.chamber_depth() && eye.ring_radius < last.ring_radius);
        assert!(eye.iris.margin_z > last.iris.margin_z, "the lens carries the iris forwards");
        for (fibre, before) in eye.fibres.iter().zip(last.fibres) {
            assert!(fibre.sag() > before.sag() && fibre.chord() < before.chord(), "{d} D: the fibres slacken");
        }
        // The ring narrows more than the lens, or the fibres would tighten.
        assert!(eye.ring_radius - eye.lens.equator_radius < last.ring_radius - last.lens.equator_radius + 1e-3);
        last = eye;
    }
    assert!(rest.fibres.iter().all(|f| f.sag() < 1e-6), "taut at rest");
    // A slack fibre keeps its length.
    for (slack, taut) in near.fibres.iter().zip(rest.fibres) {
        let length: f64 = (0..500)
            .map(|i| [i, i + 1].map(|k| slack.at(f64::from(k) / 500.0)))
            .map(|[a, b]| (a[0] - b[0]).hypot(a[1] - b[1]))
            .sum();
        assert!((length / taut.chord() - 1.0).abs() < 0.01, "{length} for {}", taut.chord());
    }
}

/// The iris stood 0.9 mm before the lens and tilted backwards to the pupil.
#[test]
fn the_iris_rests_on_the_lens_and_never_cuts_it() {
    for eye in states() {
        let FrontEye { iris, lens, accommodation_d: d, .. } = eye;
        let pupil = iris.pupil_radius;
        for r in sweep(pupil, IRIS_ROOT[0], 200) {
            let over = if r < lens.equator_radius { iris.back_z(r) - lens.surface_z(r, true) } else { 1.0 };
            assert!(over > 0.005, "{d} D, pupil {pupil}: {over} at {r}");
            // The cornea stays free.
            assert!(eye.cornea_z(r, false) - iris.front_z(r) > 0.5, "{d} D, pupil {pupil}, at {r}");
        }
        let gap = iris.margin_z - lens.surface_z(pupil, true);
        // On the lens up to a 7 mm pupil. At 8 mm the margin comes to lie over the front fibres when
        // the lens is narrow; 8.8 mm is more than the app's slider gives.
        let most = if pupil <= 3.5 { 0.011 } else if pupil <= 4.0 { 0.25 } else { 0.7 };
        assert!(gap < most, "{d} D, pupil {pupil}: gap {gap}");
        assert!(iris.margin_z > IRIS_ROOT[1], "the margin lies before the root");
        // Bow: from 0.07 ± 0.10 mm in normal eyes to 0.25 ± 0.09 mm (sources in front.rs).
        assert!((0.07..0.34).contains(&iris.bow), "{}", iris.bow);
    }
    // Mean thickness 0.37 ± 0.05 mm, PMC8131156.
    let iris = at(0.0, 2.0).iris;
    let mean = sweep(2.0, IRIS_ROOT[0], 400).map(|r| iris.thickness(r)).sum::<f64>() / 401.0;
    assert!((0.32..0.42).contains(&mean), "{mean}");
}

#[test]
fn the_fibres_hold_the_lens_and_nothing_overlaps() {
    for eye in states() {
        let lens = eye.lens;
        let ring = eye.ring();
        // Tips of the processes.
        let tip = ring[0] - PROCESS_REACH_MM;
        assert!(tip - lens.equator_radius > 0.25, "processes free of the lens: {}", tip - lens.equator_radius);
        assert!(ring[0] < PARS_PLANA[0][0] && ring[1] < IRIS_ROOT[1], "the ring lies behind the iris");
        for (i, fibre) in eye.fibres.iter().enumerate() {
            let [r, z] = fibre.capsule;
            assert!((z - lens.surface_z(r, i == 0)).abs() < 0.01 || i == 1 && (r - lens.equator_radius).abs() < 1e-9);
            // On the straight inner face from the crest to the pars plana.
            let [a, b] = [ring, PARS_PLANA[0]];
            let [dx, dy] = [b[0] - a[0], b[1] - a[1]];
            let off = (dx * (fibre.ciliary[1] - a[1]) - dy * (fibre.ciliary[0] - a[0])) / dx.hypot(dy);
            assert!(off.abs() < 1e-6, "origin on the ciliary body");
            // Between its ends a fibre touches neither the lens nor the iris.
            for t in sweep(0.05, 0.95, 18) {
                let [r, z] = fibre.at(t);
                let inside = r < lens.equator_radius && z < lens.surface_z(r, true) - 0.01 && z > lens.surface_z(r, false) + 0.01;
                assert!(!inside, "{} D: fibre {i} in the lens at {r}, {z}", eye.accommodation_d);
                if eye.iris.pupil_radius <= 4.0 && r > eye.iris.pupil_radius {
                    assert!(eye.iris.back_z(r) > z, "{} D, pupil {}: fibre {i} in the iris at {r}, {z}", eye.accommodation_d, eye.iris.pupil_radius);
                }
            }
        }
    }
}

#[test]
fn the_ray_trace_and_the_view_use_the_same_surfaces() {
    for d in sweep(0.0, FULL_D, 19) {
        let eye = at(d, 2.0);
        let trace = trace_fan(&TraceOptions::new(SchematicEye::new(24.0, d), 2.0));
        for (arc, front) in [(&trace.arcs[2], true), (&trace.arcs[3], false)] {
            let apex = arc.surface.z_at(0.0);
            assert!((CORNEAL_APEX_Z - apex - eye.lens.surface_z(0.0, front)).abs() < 1e-9);
            // The outline has the curvature of the optical surface at the apex and stays near it over
            // the central 6 mm, the zone that the measurements cover.
            let sag = (eye.lens.surface_z(0.0, front) - eye.lens.surface_z(0.05, front)).abs();
            assert!((0.05 * 0.05 / (2.0 * sag) / arc.surface.radius.abs() - 1.0).abs() < 0.01, "{d} D");
            for r in sweep(0.0, 3.0, 12) {
                let off = CORNEAL_APEX_Z - arc.surface.z_at(r) - eye.lens.surface_z(r, front);
                assert!(off.abs() < 0.12, "{d} D, front {front}, {r} mm: {off}");
            }
        }
    }
}

#[test]
fn with_age_the_lens_grows_and_accommodation_ends() {
    let mut last = FrontEye::new(0.0, 2.0, 20.0);
    for age in sweep(25.0, 70.0, 9) {
        let eye = FrontEye::new(0.0, 2.0, age);
        // Dubbelman 2001: +0.024 mm of lens and −0.010 mm of chamber each year.
        assert!((eye.lens.thickness - last.lens.thickness - 5.0 * 0.0236).abs() < 1e-6);
        assert!((eye.chamber_depth() - last.chamber_depth() + 5.0 * 0.010).abs() < 1e-6);
        assert!(eye.lens.volume() > last.lens.volume());
        last = eye;
    }
    assert_eq!(FrontEye::new(FULL_D, 2.0, 65.0).accommodation_d, 0.0);
    // The denser index of the young lens makes up for its flatter form, within a dioptre.
    for age in sweep(20.0, 60.0, 8) {
        assert!(SchematicEye::at_age(24.0, 0.0, age).refraction_d().abs() < 1.0, "{age}");
    }
}

/// Between two rows of the table the shader interpolates; the lens must not change its volume there.
#[test]
fn the_table_of_the_shader_is_fine_enough() {
    let rows = 16;
    for i in 0..rows {
        let row = |k: u32| FrontEye::of_view(f64::from(k) / f64::from(rows), 2.0).shader_values();
        let (a, b) = (row(i), row(i + 1));
        let exact = FrontEye::of_view((f64::from(i) + 0.5) / f64::from(rows), 2.0).shader_values();
        for (column, (values, exact)) in a.iter().zip(&b).zip(&exact).map(|((a, b), e)| ([0, 1, 2, 3].map(|k| 0.5 * (a[k] + b[k])), e)).enumerate() {
            for (value, exact) in values.iter().zip(exact) {
                // The sag starts steeply, so the first step is the coarsest.
                let limit = if column < 3 { 0.003 } else if i == 0 { 0.04 } else { 0.01 };
                assert!((value - exact).abs() < limit, "row {i}, column {column}: {value} for {exact}");
            }
        }
    }
}

/// `cargo run -p oculum-optics --example front_wgsl` writes them.
#[test]
fn every_shader_has_the_numbers_and_shapes_of_this_crate() {
    for (path, wanted) in front::shaders().unwrap() {
        assert!(std::fs::read_to_string(&path).unwrap() == wanted, "{} is out of date", path.display());
    }
}

/// The old ellipsoid and iris plane stood in the model, its preview, the labels and the guides.
#[test]
fn no_file_keeps_its_own_lens_or_iris() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../");
    for file in [
        "crates/oculum/src/eye/model.wgsl",
        "crates/oculum/src/eye/preview.wgsl",
        "crates/oculum/src/eye.rs",
        "crates/oculum/src/eye/view.rs",
        "crates/oculum/src/cells/view.rs",
    ] {
        let text = std::fs::read_to_string(format!("{root}{file}")).unwrap();
        for old in ["0.0, 6.45", "6.45 *", "4.65, 4.65", "9.05 ", "9.22-", "0., 5.03", "0.0, 5.03", "5.03 "] {
            assert!(!text.contains(old), "{file} has {old}");
        }
    }
}

/// The shader has one bow for every state of the sliders.
#[test]
fn the_bow_of_the_iris_is_the_same_in_every_state_of_the_app() {
    for d in sweep(0.0, FULL_D, 76) {
        for pupil in sweep(1.25, 4.0, 55) {
            let bow = at(d, pupil).iris.bow;
            assert!((bow - 0.16).abs() < 1e-9, "{d} D, pupil {pupil}: {bow}");
        }
    }
}
