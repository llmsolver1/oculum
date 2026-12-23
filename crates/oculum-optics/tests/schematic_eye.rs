//! The schematic eye against published values, against its own exact ray trace, and across the
//! whole range of the Optics Lab sliders.

use oculum_optics::*;

fn sweep(from: f64, to: f64, steps: u32) -> impl Iterator<Item = f64> {
    (0..=steps).map(move |i| from + (to - from) * f64::from(i) / f64::from(steps))
}

#[test]
fn power_and_focus_match_the_published_eye() {
    let p = SchematicEye::new(24.0, 0.0).paraxial();
    // Navarro 1985: 60.42 D in total for an eye 24.0 mm long; cornea 42.88 D, lens 21.78 D.
    assert!((p.power_d - 60.42).abs() < 0.01, "{p:?}");
    assert!((p.cornea_power_d - 42.88).abs() < 0.01, "{p:?}");
    assert!((p.lens_power_d - 21.78).abs() < 0.01, "{p:?}");
    assert!((p.focus_mm - 24.0).abs() < 0.01, "{p:?}");
    assert!(p.first_principal_mm > 1.4 && p.second_principal_mm < 2.0 && p.first_principal_mm < p.second_principal_mm);
}

/// MATH-1: the lens steepened in front but flattened behind, so full accommodation gave 1.2 D.
#[test]
fn accommodation_reaches_the_retina_in_the_trace_and_in_the_readout() {
    for wanted in sweep(0.0, 9.5, 19) {
        let focus = trace_ray(0.01, &SchematicEye::new(24.0, wanted)).focus_z;
        // Vergence of the traced focus, measured from the second principal plane of that eye.
        let p = SchematicEye::new(24.0, wanted).paraxial();
        let traced = 1000.0 * N_VITREOUS * (1.0 / (focus - p.second_principal_mm) - 1.0 / (24.0 - p.second_principal_mm));
        assert!((traced - wanted).abs() < 0.05, "wanted {wanted}, traced {traced}");
        let ev = evaluate_eye(&EyeInput { accommodation_d: wanted, ..EMMETROPE });
        assert!((ev.accommodation_d - wanted).abs() < 0.05, "{ev:?}");
    }
    let [near, relaxed] = [9.5, 0.0].map(|d| SchematicEye::new(24.0, d).surfaces());
    assert!(near[2].radius < relaxed[2].radius, "front of the lens steepens");
    assert!(near[3].radius.abs() < relaxed[3].radius.abs(), "back of the lens steepens too");
    assert!(near[2].z < relaxed[2].z && near[3].z > relaxed[3].z, "the lens thickens forwards and backwards");
    assert!(near[3].n_before > relaxed[3].n_before);
}

#[test]
fn one_millimetre_of_length_costs_what_vergence_says() {
    for length in sweep(21.0, 27.0, 12) {
        let k = |l| SchematicEye::new(l, 0.0).refraction_d();
        let slope = (k(length + 0.01) - k(length - 0.01)) / 0.02;
        let depth = length - SchematicEye::new(length, 0.0).paraxial().second_principal_mm;
        assert!((slope + 1000.0 * N_VITREOUS / (depth * depth)).abs() < 0.001);
    }
    let per_mm = SchematicEye::new(24.0, 0.0).refraction_d() - SchematicEye::new(25.0, 0.0).refraction_d();
    assert!((2.5..2.8).contains(&per_mm), "{per_mm} D/mm");
}

/// MATH-4: the blur disc was too large by the vitreous index.
#[test]
fn blur_disc_follows_similar_triangles_in_the_traced_eye() {
    for length in sweep(21.0, 27.0, 12) {
        for accommodation in [0.0, 3.0, 9.5] {
            let eye = SchematicEye::new(length, accommodation);
            // A ray near the axis scales linearly to the pupil edge.
            let traced = 2.0 * trace_ray(0.01, &eye).x_at_retina.abs() * (2.0 / 0.01);
            let disc = eye.blur_disc_mm(4.0);
            assert!((disc - traced).abs() < 0.0005 + 0.001 * traced, "{length} mm, {accommodation} D: {disc} vs {traced}");
            // Strasburger et al. 2018, eq. 1: 0.057 degrees per mm of pupil and dioptre.
            let degrees = eye.blur_arcmin(4.0) / 60.0;
            assert!((degrees - 0.0573 * 4.0 * eye.refraction_d().abs()).abs() < 0.001 * (1.0 + degrees));
        }
    }
    let one_dioptre = SchematicEye::new(24.0, 1.0).blur_disc_mm(4.0);
    assert!((one_dioptre - 0.066).abs() < 0.001, "{one_dioptre}");
}

/// MATH-5: 1 D through a 4 mm pupil read 20/120.
#[test]
fn acuity_follows_the_cited_fit() {
    let blurred = |d: f64, pupil_mm| evaluate_eye(&EyeInput { accommodation_d: d, pupil_mm, ..EMMETROPE }).acuity;
    for (dioptres, decimal) in [(0.5, 0.8), (1.0, 0.5), (2.0, 0.2), (3.0, 0.1)] {
        let a = blurred(dioptres, 4.0);
        assert!((a.decimal - decimal).abs() < 0.02, "{dioptres} D: {a:?}");
        assert!((a.log_mar + a.decimal.log10()).abs() < 1e-9);
    }
    assert_eq!(blurred(0.0, 4.0).snellen, "20/20");
    assert_eq!(blurred(1.0, 4.0).snellen, "20/40");
    assert_eq!(blurred(2.0, 4.0).snellen, "20/100");
    assert!(blurred(2.0, 2.5).decimal > blurred(2.0, 4.0).decimal, "a small pupil sharpens");
    assert_eq!(blurred(9.5, 8.0).snellen, "worse than 20/1200");
}

/// MATH-6: two thresholds let the badge say "myopic" beside "FOCUS ON RETINA · EMMETROPIC".
#[test]
fn every_readout_agrees_over_the_whole_slider_range() {
    for length in sweep(21.0, 27.0, 120) {
        for accommodation in sweep(0.0, 9.5, 10) {
            let ev = evaluate_eye(&EyeInput { axial_length_mm: length, accommodation_d: accommodation, ..EMMETROPE });
            let trace = trace_fan(&TraceOptions::new(SchematicEye::new(length, accommodation), 2.0));
            // The traced focus lies on the side the dioptres say.
            if ev.refraction_d.abs() > 0.01 {
                assert_eq!(trace.defocus_mm > 0.0, ev.refraction_d < 0.0, "{length} mm {accommodation} D");
            }
            match ev.focus {
                FocusSide::InFront => assert!(trace.defocus_mm > 0.12, "{length} {}", trace.defocus_mm),
                FocusSide::OnRetina => assert!(trace.defocus_mm.abs() < 0.24, "{length} {}", trace.defocus_mm),
                FocusSide::Behind => assert!(trace.defocus_mm < -0.12, "{length} {}", trace.defocus_mm),
            }
            assert_eq!(ev.classification, RefractionClass::of(ev.relaxed_refraction_d));
            if accommodation == 0.0 {
                assert_eq!(ev.refraction_d, ev.relaxed_refraction_d);
                assert_eq!(ev.classification == RefractionClass::Myopic, ev.focus == FocusSide::InFront);
            }
        }
    }
    // IMI: −0.50 D is already myopia.
    assert_eq!(RefractionClass::of(-0.5), RefractionClass::Myopic);
    assert_eq!(RefractionClass::of(-0.49), RefractionClass::Emmetropic);
    assert_eq!(RefractionClass::of(0.5), RefractionClass::Hyperopic);
}

#[test]
fn spectacles_need_more_minus_and_less_plus_than_the_eye() {
    for length in [21.0, 23.0, 25.3, 27.0] {
        let eye = SchematicEye::new(length, 0.0);
        let (k, lens) = (eye.refraction_d(), eye.spectacle_refraction_d());
        // Both name the same far point, seen from planes 12 mm + H apart.
        let gap = (VERTEX_DISTANCE_MM + eye.paraxial().first_principal_mm) / 1000.0;
        assert!((1.0 / lens - (1.0 / k + gap)).abs() < 1e-9);
        assert!(lens < k, "{length}: {lens} vs {k}");
        assert_eq!(lens.abs() > k.abs(), k < 0.0);
    }
}

/// MATH-17: the spot averaged a one-dimensional fan, so its size depended on the rays drawn.
#[test]
fn spot_size_is_an_area_average_independent_of_the_rays_drawn() {
    let eye = SchematicEye::new(25.3, 0.0);
    let with = |ray_count| trace_fan(&TraceOptions { ray_count, ..TraceOptions::new(eye, 2.0) });
    assert_eq!(with(5).retinal_rms_spot_mm, with(41).retinal_rms_spot_mm);
    assert_eq!(with(5).rays.len(), 5);
    // A uniformly filled disc has an RMS radius of its diameter / (2·√2).
    let narrow = trace_fan(&TraceOptions::new(eye, 0.25));
    assert!((narrow.retinal_rms_spot_mm / narrow.retinal_spot_mm - 0.3536).abs() < 0.003);
    // Spherical aberration spreads the best focus, but by far less than a dioptre of defocus.
    let sharp = trace_fan(&TraceOptions::new(SchematicEye::new(24.0, 0.0), 2.0));
    assert!((0.002..0.02).contains(&sharp.retinal_rms_spot_mm), "{}", sharp.retinal_rms_spot_mm);
    let marginal = trace_ray(2.0, &SchematicEye::new(24.0, 0.0)).focus_z;
    assert!(marginal < sharp.paraxial_focus_z, "the relaxed eye has positive spherical aberration");
}

/// MATH-24: a ray outside the lens skipped a surface and still counted as valid.
#[test]
fn rays_outside_the_lens_are_vignetted() {
    let eye = SchematicEye::new(24.0, 9.5);
    for height in [-5.7, 5.7, 5.9, 9.0] {
        let ray = trace_ray(height, &eye);
        assert_eq!(ray.error, Some(RayError::Vignetted), "{height}");
        assert!(ray.x_at_retina.is_nan());
    }
    // Every pupil of the app (radius up to 4 mm) reaches the retina through all four surfaces.
    for height in sweep(-4.0, 4.0, 40) {
        for accommodation in [0.0, 9.5] {
            let ray = trace_ray(height, &SchematicEye::new(24.0, accommodation));
            assert!(ray.error.is_none() && ray.points.len() == 6, "{height}");
            let mirrored = trace_ray(-height, &SchematicEye::new(24.0, accommodation));
            assert!((ray.x_at_retina + mirrored.x_at_retina).abs() < 1e-12);
        }
    }
}

#[test]
fn traced_points_lie_on_the_drawn_surfaces_and_obey_snell() {
    let eye = SchematicEye::new(24.0, 4.0);
    let ray = trace_ray(3.0, &eye);
    for (surface, at) in eye.surfaces().iter().zip(&ray.points[1..]) {
        assert!((surface.z_at(at.x) - at.z).abs() < 1e-9);
    }
    // Snell in its scalar form at the front of the cornea, with a numerical surface normal.
    let front = eye.surfaces()[0];
    let [p, q] = [ray.points[1], ray.points[2]];
    let tilt = ((front.z_at(p.x + 1e-5) - front.z_at(p.x - 1e-5)) / 2e-5).atan();
    let refracted = ((q.x - p.x) / (q.z - p.z)).atan();
    assert!((tilt.sin() - 1.376 * (tilt + refracted).sin()).abs() < 1e-6);
}

/// MATH-25: past 62 years the mean amplitude exceeded the maximum.
#[test]
fn accommodation_amplitude_falls_to_zero_with_age() {
    assert!((amplitude_of_accommodation(30.0).mean - 9.5).abs() < 1e-9);
    let mut last = f64::INFINITY;
    for age in sweep(5.0, 100.0, 95) {
        let a = amplitude_of_accommodation(age);
        assert!(a.min <= a.mean && a.mean <= last && a.min >= 0.0, "{age}: {a:?}");
        last = a.mean;
    }
    assert_eq!(amplitude_of_accommodation(70.0).mean, 0.0);
    assert_eq!(reading_add(30.0, 40.0), 0.0);
    assert_eq!(reading_add(70.0, 40.0), 2.5);
}

/// Navarro's own term gave 0.03 mm of thickening for each dioptre.
#[test]
fn the_lens_thickens_as_measured_and_the_relaxed_eye_stays_as_published() {
    let [rest, near] = [0.0, 9.5].map(|d| SchematicEye::new(24.0, d).surfaces());
    let thickness = |s: &[RaySurface; 4]| s[3].z - s[2].z;
    // 13 in-vivo studies, table 4 of doi:10.1364/BOE.9.001272.
    let rate = (thickness(&near) - thickness(&rest)) / 9.5;
    assert!((0.04..0.08).contains(&rate), "{rate} mm/D");
    assert_eq!((rest[2].z, thickness(&rest)), (0.55 + 3.05, 4.0));
    assert_eq!(SchematicEye::new(24.0, 3.0), SchematicEye::at_age(24.0, 3.0, REFERENCE_AGE));
}
