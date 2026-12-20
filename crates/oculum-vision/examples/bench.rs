//! Native micro-benchmarks for the pure OCULUM domain crates.
//! Run: cargo run --release -p oculum-vision --example bench
use std::hint::black_box;
use std::time::Instant;

use oculum_optics::{EMMETROPE, TraceOptions, evaluate_reduced_eye, trace_fan};
use oculum_vision::{
    AuraMode, MonocularEye, ScenarioFrameOptions, ScenarioId, binocular_metrics, evaluate_field,
    field_metrics, frame_for_scenario, sample_binocular, sample_field,
};

fn bench<F: FnMut()>(name: &str, iters: usize, mut f: F) {
    // warm-up
    for _ in 0..(iters / 10).max(1) {
        f();
    }
    let t0 = Instant::now();
    for _ in 0..iters {
        f();
    }
    let dt = t0.elapsed().as_secs_f64() * 1000.0 / iters as f64;
    let label = if dt >= 1.0 {
        format!("{dt:.2} ms/op")
    } else if dt >= 0.001 {
        format!("{:.1} µs/op", dt * 1000.0)
    } else {
        format!("{:.0} ns/op", dt * 1_000_000.0)
    };
    println!("{name:<62} {label:>14}");
}

fn main() {
    println!("OCULUM domain micro-benchmarks (native x86_64 release build)");
    let od26 = frame_for_scenario(ScenarioId::Baseline, 2026.0, &ScenarioFrameOptions::default());
    let od14 = frame_for_scenario(ScenarioId::Baseline, 2014.0, &ScenarioFrameOptions::default());
    let vaso = frame_for_scenario(ScenarioId::Vasospasm, 180.0, &ScenarioFrameOptions::default());
    let aura = frame_for_scenario(
        ScenarioId::MigraineAura,
        1080.0,
        &ScenarioFrameOptions { aura_mode: AuraMode::Aura, ..Default::default() },
    );
    let immune = frame_for_scenario(ScenarioId::Immune, 2026.0, &ScenarioFrameOptions::default());

    bench("evaluate_field (baseline OD 2026, 12 lesions + blind spot)", 500_000, || {
        black_box(evaluate_field(&od26.od, 6.5, 4.0, 0.0));
    });
    bench("evaluate_field (miss / outside every lesion)", 500_000, || {
        black_box(evaluate_field(&od26.od, 80.0, 60.0, 0.0));
    });
    bench("evaluate_binocular implicit through frame (evaluate_field OD)", 200_000, || {
        black_box(evaluate_field(&od26.od, -3.0, 2.0, 0.0));
    });
    bench("sample_field 160×144 (perimetry grid, baseline OD)", 60, || {
        black_box(sample_field(&od26.od, 0.0, 160, 144));
    });
    bench("sample_binocular 160×144", 40, || {
        black_box(sample_binocular(&od26.od, &od26.os, 0.0, 160, 144));
    });
    bench("field_metrics 121×121 (baseline OD 2026)", 20, || {
        black_box(field_metrics(&od26.od, 0.0));
    });
    bench("binocular_metrics 121×121", 10, || {
        black_box(binocular_metrics(&od26.od, &od26.os, 0.0));
    });
    bench("frame_for_scenario baseline 2026 (both eyes + overlays)", 20, || {
        black_box(frame_for_scenario(ScenarioId::Baseline, 2026.0, &ScenarioFrameOptions::default()));
    });
    bench("frame_for_scenario baseline 2014", 20, || {
        black_box(frame_for_scenario(ScenarioId::Baseline, 2014.0, &ScenarioFrameOptions::default()));
    });
    bench("frame_for_scenario vasospasm 180 s", 20, || {
        black_box(frame_for_scenario(ScenarioId::Vasospasm, 180.0, &ScenarioFrameOptions::default()));
    });
    bench("frame_for_scenario migraine aura 1080 s", 20, || {
        black_box(frame_for_scenario(
            ScenarioId::MigraineAura,
            1080.0,
            &ScenarioFrameOptions { aura_mode: AuraMode::Aura, ..Default::default() },
        ));
    });
    bench("frame_for_scenario immune 2026 (seeded micro-scotomas)", 10, || {
        black_box(frame_for_scenario(ScenarioId::Immune, 2026.0, &ScenarioFrameOptions::default()));
    });
    bench("trace_fan (17 rays, 4 spherical surfaces)", 2000, || {
        let mut o = TraceOptions::new(24.0, 0.0, 2.5);
        o.ray_count = Some(17);
        black_box(trace_fan(&o));
    });
    bench("evaluate_reduced_eye (emmetrope)", 500_000, || {
        black_box(evaluate_reduced_eye(&EMMETROPE));
    });

    let od26m = field_metrics(&od26.od, 0.0);
    let od14m = field_metrics(&od14.od, 0.0);
    let od26os = field_metrics(&od26.os, 0.0);
    let ou = binocular_metrics(&od26.od, &od26.os, 0.0);
    let vaso_m = field_metrics(&vaso.od, 180.0);
    let aura_m = field_metrics(&aura.od, 1080.0);
    let imm_ou = binocular_metrics(&immune.od, &immune.os, 2026.0);
    println!("\nCalibration / verification values");
    println!("  baseline OD 2014 central30 = {:.2}%  lesions={}", od14m.central30_loss_pct, od14m.lesion_count);
    println!("  baseline OD 2026 central30 = {:.2}%  full={:.2}%  lesions={}", od26m.central30_loss_pct, od26m.full_field_loss_pct, od26m.lesion_count);
    println!("  baseline OS 2026 central30 = {:.2}%  lesions={}", od26os.central30_loss_pct, od26os.lesion_count);
    println!("  binocular OU 2026 central30 = {:.2}%  full={:.2}%", ou.central30_loss_pct, ou.full_field_loss_pct);
    println!("  vasospasm OD peak 180 s central30 = {:.2}%  peak glow={:.2}", vaso_m.central30_loss_pct, vaso_m.peak_glow);
    println!("  aura OD 1080 s central30 = {:.2}%  peak glow={:.2}", aura_m.central30_loss_pct, aura_m.peak_glow);
    println!("  immune OU 2026 central30 = {:.2}%", imm_ou.central30_loss_pct);
    let _ = MonocularEye::OD;
}
