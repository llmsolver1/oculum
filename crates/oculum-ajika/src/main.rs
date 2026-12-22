//! OCULUM's native Ajika dev tool.
//!
//! The browser app computes its field maps in Rust/wasm; when iterating on scenarios, optics and
//! calibration numbers it is much faster to ask Ajika for the memoised answer instead of rerunning
//! every computation. This binary declares typed Ajika inputs (scenario clock, eye, optics
//! parameters) and incremental queries over the shared `oculum-*` crates, persisting results in a
//! local redb-backed cache. Unchanged inputs execute 0 queries on the next run; changing only the
//! clock reuses static scenario metadata and increments only the frame/metrics queries.
//!
//! Usage:
//!   cargo run -p oculum-ajika -- frame baseline 2026
//!   cargo run -p oculum-ajika -- frame migraine-aura 1080 tia OU
//!   cargo run -p oculum-ajika -- optics 25.3 0 0.68
//!   cargo run -p oculum-ajika -- suite
//!   cargo run -p oculum-ajika -- bench
//!   cargo run -p oculum-ajika -- --memory frame baseline 2026

use std::path::PathBuf;
use std::time::{Duration, Instant};

use ajika::{Database, DatabaseOptions, Db, Inputs, Retention};
use oculum_optics::{EyeInput, SchematicEye, TraceOptions, evaluate_eye, trace_fan};
use oculum_vision::{
    AuraMode, Eye, MonocularEye, ScenarioFrame, ScenarioFrameOptions, ScenarioId, Side, binocular_metrics,
    field_metrics, frame_for_scenario, scenario_by_id,
};

#[ajika::input(key = String)]
struct VisionInput {
    scenario: String,
    t_milli: i64,
    aura: String,
    scen_eye: String,
    eye: String,
    fov: u32,
}

#[ajika::input(key = String)]
struct OpticsInput {
    axial_micro_mm: i64,
    accommodation_permille: i64,
    light_permille: i64,
}

#[derive(Debug, Clone, PartialEq, wincode::SchemaRead, wincode::SchemaWrite)]
struct ScenarioInfo {
    id: String,
    title: String,
    short_title: String,
    tier: String,
    summary: String,
    caveats: Vec<String>,
    default_t: f64,
    play_speed: f64,
}

#[derive(Debug, Clone, PartialEq, wincode::SchemaRead, wincode::SchemaWrite)]
struct FrameReport {
    scenario_id: String,
    tier: String,
    caption: String,
    time_label: String,
    overlay_count: u32,
    od_central30: f64,
    os_central30: f64,
    ou_central30: f64,
    od_full: f64,
    os_full: f64,
    od_lesions: u32,
    os_lesions: u32,
    peak_glow: f64,
}

#[derive(Debug, Clone, PartialEq, wincode::SchemaRead, wincode::SchemaWrite)]
struct OpticsReport {
    axial_mm: f64,
    accommodation: f64,
    light: f64,
    paraxial_focus_mm: f64,
    defocus_mm: f64,
    retinal_rms_spot_um: f64,
    refraction_d: f64,
    classification: String,
    blur_um: f64,
    snellen: String,
    log_mar: f64,
    ray_count: u32,
}

fn parse_aura(s: &str) -> AuraMode {
    if s.eq_ignore_ascii_case("tia") {
        AuraMode::Tia
    } else {
        AuraMode::Aura
    }
}

fn parse_monocular(s: &str) -> MonocularEye {
    if s.eq_ignore_ascii_case("OS") {
        MonocularEye::OS
    } else {
        MonocularEye::OD
    }
}

fn t_milli_to_f64(v: i64) -> f64 {
    v as f64 / 1000.0
}

/// Static metadata only depends on the scenario id; changing the episode clock does not rerun it.
#[ajika::query]
fn scenario_info(db: &Db<'_>, key: String) -> ajika::Result<ScenarioInfo> {
    let input = VisionInput::at(key);
    let id = input.scenario(db)?;
    let parsed = ScenarioId::parse(&id).unwrap_or(ScenarioId::Baseline);
    let sc = scenario_by_id(parsed);
    Ok(ScenarioInfo {
        id: sc.id.as_str().to_string(),
        title: sc.title.to_string(),
        short_title: sc.short_title.to_string(),
        tier: sc.tier.label().to_string(),
        summary: sc.summary.to_string(),
        caveats: sc.caveats.iter().map(|s| (*s).to_string()).collect(),
        default_t: sc.time.default_t,
        play_speed: sc.time.play_speed,
    })
}

/// Everything the 3D views draw for a frame: marks, a blocked vessel and haze in each eye, and the
/// one wave or loss on the visual cortex.
fn overlay_count(frame: &ScenarioFrame) -> u32 {
    let in_eye = |eye| {
        let o = frame.overlay(eye);
        o.marks.len() as u32 + u32::from(o.vessel.is_some()) + u32::from(o.haze > 0.0)
    };
    in_eye(MonocularEye::OD) + in_eye(MonocularEye::OS) + u32::from(frame.cortex.is_some())
}

/// The expensive field frame + metrics; reads all clock/eye inputs and depends on scenario_info.
#[ajika::query]
fn frame_report(db: &Db<'_>, key: String) -> ajika::Result<FrameReport> {
    let input = VisionInput::at(key.clone());
    let info = scenario_info(db, key)?;
    let id = ScenarioId::parse(&info.id).unwrap_or(ScenarioId::Baseline);
    let sc = scenario_by_id(id);
    let t = t_milli_to_f64(input.t_milli(db)?);
    let aura = parse_aura(&input.aura(db)?);
    let scen_eye = parse_monocular(&input.scen_eye(db)?);
    let report = frame_for_scenario(
        id,
        t,
        &ScenarioFrameOptions {
            aura_mode: aura,
            side: Side::Right,
            eye: Some(scen_eye),
        },
    );
    let od = field_metrics(&report.od, report.t);
    let os = field_metrics(&report.os, report.t);
    let ou = binocular_metrics(&report.od, &report.os, report.t);
    Ok(FrameReport {
        scenario_id: sc.id.as_str().to_string(),
        tier: sc.tier.label().to_string(),
        caption: report.caption.clone(),
        time_label: report.time_label.clone(),
        overlay_count: overlay_count(&report),
        od_central30: od.central30_loss_pct,
        os_central30: os.central30_loss_pct,
        ou_central30: ou.central30_loss_pct,
        od_full: od.full_field_loss_pct,
        os_full: os.full_field_loss_pct,
        od_lesions: od.lesion_count as u32,
        os_lesions: os.lesion_count as u32,
        peak_glow: ou.peak_glow,
    })
}

/// Summary metrics derived from the cached frame; a pure consumer query for callers that only
/// need numbers (e.g. benchmark tables or regression checks).
#[ajika::query]
fn compact_metrics(db: &Db<'_>, key: String) -> ajika::Result<Vec<f64>> {
    let r = frame_report(db, key)?;
    Ok(vec![
        r.od_central30,
        r.os_central30,
        r.ou_central30,
        r.od_full,
        r.os_full,
        r.peak_glow,
    ])
}

#[ajika::query]
fn optics_report(db: &Db<'_>, key: String) -> ajika::Result<OpticsReport> {
    let input = OpticsInput::at(key);
    let axial = input.axial_micro_mm(db)? as f64 / 1_000_000.0;
    let accommodation = input.accommodation_permille(db)? as f64 / 1000.0;
    let light = input.light_permille(db)? as f64 / 1000.0;
    let light_t = light.clamp(0.0, 1.0);
    let s = light_t * light_t * (3.0 - 2.0 * light_t);
    let pupil_r = (4.0 + (1.25 - 4.0) * s).clamp(1.25, 4.2);
    let accommodation_d = accommodation * 9.5;
    let opts = TraceOptions::new(SchematicEye::new(axial, accommodation_d), pupil_r);
    let trace = trace_fan(&TraceOptions { ray_count: 17, ..opts });
    let ev = evaluate_eye(&EyeInput { axial_length_mm: axial, accommodation_d, pupil_mm: 2.0 * pupil_r, age: 30.0 });
    Ok(OpticsReport {
        axial_mm: axial,
        accommodation,
        light,
        paraxial_focus_mm: trace.paraxial_focus_z,
        defocus_mm: trace.defocus_mm,
        retinal_rms_spot_um: trace.retinal_rms_spot_mm * 1000.0,
        refraction_d: ev.refraction_d,
        classification: ev.classification.label().to_string(),
        blur_um: ev.blur_disc_mm * 1000.0,
        snellen: ev.acuity.snellen.clone(),
        log_mar: ev.acuity.log_mar,
        ray_count: trace.rays.len() as u32,
    })
}

const CACHE_KEY: &str = "current";

fn parse_i64(s: &str) -> Option<i64> {
    s.parse::<f64>().ok().map(|v| (v * 1000.0).round() as i64)
}

fn set_vision_inputs(db: &mut Database, scenario: &str, t: Option<f64>, aura: &str, eye: &str) -> Result<(), String> {
    let id = ScenarioId::parse(scenario).ok_or_else(|| format!("unknown scenario: {scenario}"))?;
    let sc = scenario_by_id(id);
    let t = t.unwrap_or(sc.time.default_t);
    db.update_inputs(|update| {
        let input = VisionInput::at(CACHE_KEY.to_string());
        input.set_scenario(update, id.as_str().to_string())?;
        input.set_t_milli(update, (t * 1000.0).round() as i64)?;
        input.set_aura(update, if matches!(parse_aura(aura), AuraMode::Tia) { "tia".to_string() } else { "aura".to_string() })?;
        input.set_scen_eye(update, match parse_monocular(eye) { MonocularEye::OS => "OS", _ => "OD" }.to_string())?;
        input.set_eye(update, "OU".to_string())?;
        input.set_fov(update, 30)?;
        Ok(())
    })
    .map_err(|e| e.to_string())
}

fn set_optics_inputs(db: &mut Database, axial: f64, accommodation: f64, light: f64) -> Result<(), String> {
    db.update_inputs(|update| {
        let input = OpticsInput::at(CACHE_KEY.to_string());
        input.set_axial_micro_mm(update, (axial * 1_000_000.0).round() as i64)?;
        input.set_accommodation_permille(update, (accommodation * 1000.0).round() as i64)?;
        input.set_light_permille(update, (light * 1000.0).round() as i64)?;
        Ok(())
    })
    .map_err(|e| e.to_string())
}

/// Name under which results are saved. It changes with every build: Ajika cannot see that the
/// engine crates were edited, and would hand out numbers of the old engine.
fn epoch() -> Result<String, String> {
    let program = std::env::current_exe().and_then(|p| p.metadata()).map_err(|e| e.to_string())?;
    let built = program.modified().map_err(|e| e.to_string())?;
    let since = built.duration_since(std::time::UNIX_EPOCH).map_err(|e| e.to_string())?;
    Ok(format!("oculum-ajika-{}-{}", since.as_nanos(), program.len()))
}

fn open_db(memory: bool) -> Result<Database, String> {
    let limits = Retention {
        max_entries: 20_000,
        max_bytes: 256 * 1024 * 1024,
        max_idle: Duration::from_secs(30 * 24 * 60 * 60),
    };
    let options = DatabaseOptions::new(limits);
    if memory {
        Ok(Database::memory(Inputs::default(), (), options))
    } else {
        let dir = PathBuf::from(".ajika-cache/oculum-ajika");
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        Database::open(&dir, &epoch()?, Inputs::default(), (), options).map_err(|e| e.to_string())
    }
}

fn cmd_frame(db: &mut Database, args: &[String]) -> Result<(), String> {
    let scenario = args.first().map(String::as_str).unwrap_or("baseline");
    let t = args.get(1).and_then(|s| s.parse::<f64>().ok());
    let aura = args.get(2).map(String::as_str).unwrap_or("aura");
    let eye = args.get(3).map(String::as_str).unwrap_or("OD");
    set_vision_inputs(db, scenario, t, aura, eye)?;
    let t0 = Instant::now();
    let report = db
        .run(|db| {
            let r = frame_report(db, CACHE_KEY.to_string())?;
            let _ = compact_metrics(db, CACHE_KEY.to_string())?;
            Ok(r)
        })
        .map_err(|e| e.to_string())?;
    let elapsed = t0.elapsed();
    let info = db.run(|db| scenario_info(db, CACHE_KEY.to_string())).map_err(|e| e.to_string())?;
    let stats = db.statistics();
    println!("OCULUM · Ajika frame · {} ({})", info.title, report.tier);
    println!("  clock      {}", report.time_label);
    println!("  caption    {}", report.caption);
    println!(
        "  central30  OD {:.2}%  OS {:.2}%  OU {:.2}%   full OD {:.2}% OS {:.2}%",
        report.od_central30, report.os_central30, report.ou_central30, report.od_full, report.os_full
    );
    println!(
        "  lesions    OD {}  OS {}   overlays {}   peak glow {:.3}",
        report.od_lesions, report.os_lesions, report.overlay_count, report.peak_glow
    );
    println!(
        "  ajika      {:.2} ms wall · executed {} · validated {} · decoded {} · reused {}",
        elapsed.as_secs_f64() * 1000.0,
        stats.executed,
        stats.validated,
        stats.decoded,
        stats.hits
    );
    Ok(())
}

fn cmd_optics(db: &mut Database, args: &[String]) -> Result<(), String> {
    let axial = args.first().and_then(|s| s.parse::<f64>().ok()).unwrap_or(24.0);
    let acc = args.get(1).and_then(|s| s.parse::<f64>().ok()).unwrap_or(0.0);
    let light = args.get(2).and_then(|s| s.parse::<f64>().ok()).unwrap_or(0.68);
    set_optics_inputs(db, axial, acc, light)?;
    let t0 = Instant::now();
    let r = db
        .run(|db| optics_report(db, CACHE_KEY.to_string()))
        .map_err(|e| e.to_string())?;
    let elapsed = t0.elapsed();
    let stats = db.statistics();
    println!("OCULUM · Ajika optics · axial {:.2} mm · accommodation {:.2} · light {:.2}", r.axial_mm, r.accommodation, r.light);
    println!(
        "  trace      paraxial focus {:.2} mm · defocus {:+.2} mm · RMS spot {:.1} µm · {} rays",
        r.paraxial_focus_mm, r.defocus_mm, r.retinal_rms_spot_um, r.ray_count
    );
    println!(
        "  readout    {} · refraction {:+.2} D · blur {:.1} µm · acuity {} (logMAR {:.2})",
        r.classification, r.refraction_d, r.blur_um, r.snellen, r.log_mar
    );
    println!(
        "  ajika      {:.2} ms wall · executed {} · validated {} · decoded {} · reused {}",
        elapsed.as_secs_f64() * 1000.0,
        stats.executed,
        stats.validated,
        stats.decoded,
        stats.hits
    );
    Ok(())
}

fn cmd_suite(db: &mut Database) -> Result<(), String> {
    let t0 = Instant::now();
    println!("OCULUM · Ajika scenario suite (default clock)");
    for id in ScenarioId::ALL {
        let sc = scenario_by_id(id);
        let eye = if sc.active_eye_default == Eye::OS { "OS" } else { "OD" };
        set_vision_inputs(db, id.as_str(), None, "aura", eye)?;
        let r = db
            .run(|db| frame_report(db, CACHE_KEY.to_string()))
            .map_err(|e| e.to_string())?;
        println!(
            "  {:<13} {:>6}  OD {:>5.2}%  OS {:>5.2}%  OU {:>5.2}%  lesions {}/{}  overlays {}",
            r.scenario_id, r.time_label, r.od_central30, r.os_central30, r.ou_central30, r.od_lesions, r.os_lesions, r.overlay_count
        );
    }
    let stats = db.statistics();
    println!("  {:.2} ms wall · executed {} · reused {}", t0.elapsed().as_secs_f64() * 1000.0, stats.executed, stats.hits);
    Ok(())
}

fn cmd_bench(db: &mut Database) -> Result<(), String> {
    // Warm the persistent cache, then time a burst of small clock edits.
    set_vision_inputs(db, "baseline", Some(2026.0), "aura", "OD")?;
    db.run(|db| frame_report(db, CACHE_KEY.to_string())).map_err(|e| e.to_string())?;
    let warm = Instant::now();
    for i in 0..40 {
        let t = 2014.0 + (i as f64) * 0.3;
        set_vision_inputs(db, "baseline", Some(t), "aura", "OD")?;
        let _ = db.run(|db| compact_metrics(db, CACHE_KEY.to_string())).map_err(|e| e.to_string())?;
    }
    let burst = warm.elapsed();
    // Now repeat an already-seen clock value: static metadata + frame are reused from cache.
    set_vision_inputs(db, "baseline", Some(2017.0), "aura", "OD")?;
    let hit_t0 = Instant::now();
    let r = db.run(|db| frame_report(db, CACHE_KEY.to_string())).map_err(|e| e.to_string())?;
    let hit = hit_t0.elapsed();
    let stats = db.statistics();
    println!("OCULUM · Ajika iteration benchmark");
    println!("  40 clock edits (2014.0 → 2025.7, baseline OD): {:.2} ms total · {:.2} ms/edit", burst.as_secs_f64() * 1000.0, burst.as_secs_f64() * 1000.0 / 40.0);
    println!("  revisiting 2017.0 (cached): {:.3} ms wall · OD {:.2}%", hit.as_secs_f64() * 1000.0, r.od_central30);
    println!("  totals: executed {} · validated {} · decoded {} · reused {}", stats.executed, stats.validated, stats.decoded, stats.hits);
    Ok(())
}

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let memory = if args.first().map(String::as_str) == Some("--memory") {
        args.remove(0);
        true
    } else {
        false
    };
    let mut db = match open_db(memory) {
        Ok(db) => db,
        Err(e) => {
            eprintln!("failed to open Ajika cache: {e}");
            std::process::exit(1);
        }
    };
    let cmd = args.first().map(String::as_str).unwrap_or("help");
    let rest = if args.len() > 1 { &args[1..] } else { &[] };
    let result = match cmd {
        "frame" => cmd_frame(&mut db, rest),
        "optics" => cmd_optics(&mut db, rest),
        "suite" => cmd_suite(&mut db),
        "bench" => cmd_bench(&mut db),
        _ => {
            println!("OCULUM · Ajika incremental cache (native dev tool)\n");
            println!("Usage: cargo run -p oculum-ajika -- [--memory] <command>\n");
            println!("  frame <scenario> [t] [aura|tia] [OD|OS]   scenario frame, metrics & caption");
            println!("  optics <axial_mm> <accommodation> <light> optics trace and readout");
            println!("  suite                                     all scenarios at default clocks");
            println!("  bench                                     40 clock edits + cached revisit");
            println!("\nPersistent cache: .ajika-cache/oculum-ajika (redb). Run repeatedly to see executed=0.");
            Ok(())
        }
    };
    if let Err(e) = result {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
    // Keep parse_i64 referenced for future argument parsing without warnings.
    let _ = parse_i64("0");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn count(id: ScenarioId, t: f64) -> (u32, usize) {
        let f = frame_for_scenario(id, t, &ScenarioFrameOptions::default());
        let marks = [MonocularEye::OD, MonocularEye::OS].map(|e| f.overlay(e).marks.len()).iter().sum();
        (overlay_count(&f), marks)
    }

    #[test]
    fn overlays_are_more_than_marks_on_the_retina() {
        assert_eq!(count(ScenarioId::Healthy, 0.0), (0, 0));
        let (all, marks) = count(ScenarioId::Baseline, 2026.0);
        assert_eq!(all as usize, marks);
        // The aura adds nothing to the retina, but one wave on the cortex.
        let (all, marks) = count(ScenarioId::MigraineAura, 600.0);
        assert_eq!(all as usize, marks + 1);
        // The spasm is a patch and a narrowed artery in one eye.
        assert_eq!(count(ScenarioId::Vasospasm, 240.0), (2, 1));
    }
}
