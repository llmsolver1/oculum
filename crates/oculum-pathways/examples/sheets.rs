//! Writes one SVG page for each state given on the command line: maps, result, reasons. A tool to look
//! at the model without the app.
//!
//! `cargo run -p oculum-pathways --example sheets --release -- OUT_DIR [STATE ...]`

use oculum_pathways::heart::{self, muscle::LEADS};
use oculum_pathways::layout::{View, Window, is_cell, map};
use oculum_pathways::why::{Reason, source_by_key};
use oculum_pathways::{Effect, Fault, Layer, Mesh, Organ, State, effect, eye};
use oculum_vision::{evaluate_field, natural_limit_deg};
use std::fmt::Write as _;

const INK: &str = "#1d2733";
const SOFT: &str = "#69788a";

fn text(out: &mut String, x: f32, y: f32, size: f32, colour: &str, extra: &str, s: &str) {
    let s = s.replace('&', "&amp;").replace('<', "&lt;");
    let _ = writeln!(out, r#"<text x="{x:.1}" y="{y:.1}" font-size="{size}" fill="{colour}" {extra}>{s}</text>"#);
}

/// Green when all is left, red when nothing is.
fn colour(left: f64, blood: bool) -> &'static str {
    match (left, blood) {
        (l, true) if l >= 0.99 => "#c8433c",
        (l, true) if l >= 0.5 => "#d79a4a",
        (_, true) => "#9aa4ae",
        (l, false) if l >= 0.99 => "#2f7f86",
        (l, false) if l >= 0.5 => "#d79a4a",
        _ => "#9aa4ae",
    }
}

fn draw_map(out: &mut String, state: &State, left: &[f64], layer: Layer, w: Window, at: (f32, f32)) {
    let network = &state.network();
    let (m, letters) = (&map(network, layer, w), w.letters);
    let _ = writeln!(out, r#"<g transform="translate({},{})">"#, at.0, at.1);
    let value = |key: &str| network.index(key).map_or(1.0, |i| left[i]);
    let blood = matches!(layer, Layer::Supply | Layer::Blood);
    let place = |key: &str| m.placed.iter().find(|p| p.key == key).map(|p| p.at);
    for (a, b) in &m.lines {
        if let (Some(p), Some(q)) = (place(a), place(b)) {
            let v = value(b);
            let dash = if v < 0.5 { r#"stroke-dasharray="4 4""# } else { "" };
            let _ = writeln!(out, r#"<line x1="{:.1}" y1="{:.1}" x2="{:.1}" y2="{:.1}" stroke="{}" stroke-width="3" stroke-linecap="round" {dash}/>"#, p.0, p.1, q.0, q.1, colour(v, blood));
        }
    }
    for p in &m.placed {
        let Some(part) = network.part(p.key) else { continue };
        let v = value(p.key);
        let ring = match (state.fault(p.key), part.mesh) {
            (Some(_), _) => r#"stroke="black" stroke-width="3""#,
            (None, Mesh::None) => r##"stroke="#ffffff" stroke-width="1" stroke-dasharray="2 2""##,
            _ => r#"stroke="white" stroke-width="1""#,
        };
        let _ = writeln!(out, r#"<circle cx="{:.1}" cy="{:.1}" r="{:.1}" fill="{}" {ring}/>"#, p.at.0, p.at.1, p.radius, colour(v, blood));
        let c = if is_cell(part) { "white" } else { INK };
        text(out, p.label.x, p.label.y + p.label.h * 0.76, letters, c, &format!(r#"textLength="{:.1}""#, p.label.w), part.short);
    }
    out.push_str("</g>\n");
}

fn reasons(out: &mut String, why: &[Reason], x: f32, mut y: f32, width: usize) {
    text(out, x, y, 18.0, INK, r#"font-weight="600""#, "Why");
    y += 24.0;
    for r in why {
        let mut line = String::new();
        let mut lines = Vec::new();
        for word in r.rule.text.split(' ') {
            if line.len() + word.len() > width {
                lines.push(std::mem::take(&mut line));
            }
            line.push_str(word);
            line.push(' ');
        }
        lines.push(line);
        for l in lines {
            text(out, x, y, 13.0, INK, "", l.trim());
            y += 17.0;
        }
        let from: Vec<String> = r.rule.sources.iter().filter_map(|k| source_by_key(k)).map(|s| format!("{} {} (PMID {})", s.authors.split(' ').next().unwrap_or(""), s.year, s.pmid)).collect();
        for pair in from.chunks(3) {
            text(out, x, y, 10.0, SOFT, "", &pair.join(" · "));
            y += 13.0;
        }
        y += 9.0;
    }
    text(out, x, y + 6.0, 11.0, SOFT, "", "A calculated teaching model. Not for judging a person.");
}

fn heart_page(out: &mut String, state: &State, e: &heart::Effect) {
    let network = state.network();
    let w = Window { width: 430.0, height: 560.0, letters: 11.0, view: View::Whole };
    for (i, layer) in [Layer::Supply, Layer::Current].into_iter().enumerate() {
        let x = 30.0 + 450.0 * i as f32;
        text(out, x, 80.0, 16.0, SOFT, "", layer.name());
        draw_map(out, state, &e.left, layer, w, (x, 90.0));
    }
    // 3 × 4 leads, 2.5 s each, then II for 10 s: 25 mm/s and 10 mm/mV, 4 px for each mm.
    let (x0, y0, mm) = (30.0, 690.0, 4.0);
    let (width, height) = (250.0 * mm, 4.0 * 26.0 * mm);
    let _ = writeln!(out, r##"<rect x="{x0}" y="{y0}" width="{width}" height="{height}" fill="#fff6f4"/>"##);
    for i in 0..=250 {
        let (x, c) = (x0 + i as f32 * mm, if i % 5 == 0 { "#efb8b0" } else { "#f9e2de" });
        let _ = writeln!(out, r#"<line x1="{x}" y1="{y0}" x2="{x}" y2="{}" stroke="{c}" stroke-width="0.6"/>"#, y0 + height);
    }
    for i in 0..=104 {
        let (y, c) = (y0 + i as f32 * mm, if i % 5 == 0 { "#efb8b0" } else { "#f9e2de" });
        let _ = writeln!(out, r#"<line x1="{x0}" y1="{y}" x2="{}" y2="{y}" stroke="{c}" stroke-width="0.6"/>"#, x0 + width);
    }
    let strip = e.strip(10.0, 4.0);
    let mut curve = |lead: usize, column: usize, row: usize, from: f64, seconds: f64| {
        let (x, y) = (x0 + column as f32 * 62.5 * mm, y0 + (row as f32 * 26.0 + 14.0) * mm);
        let mut path = String::new();
        for i in 0..(seconds * 250.0) as usize {
            let mv = strip[lead][((from * 250.0) as usize + i).min(strip[lead].len() - 1)];
            let _ = write!(path, "{:.1},{:.1} ", x + i as f32 * 0.1 * mm, y - mv as f32 * 10.0 * mm);
        }
        let _ = writeln!(out, r#"<polyline points="{path}" fill="none" stroke="{INK}" stroke-width="1.3"/>"#);
        text(out, x + 4.0, y - 8.0 * mm, 12.0, INK, r#"font-weight="600""#, LEADS[lead]);
    };
    for lead in 0..12 {
        curve(lead, lead / 3, lead % 3, (lead / 3) as f64 * 2.5, 2.5);
    }
    curve(1, 0, 3, 0.0, 10.0);
    let n = &e.numbers;
    let pr = n.pr_ms.map_or("not fixed".into(), |p| format!("{p:.0} ms"));
    let line = format!("Rate {:.0}/min · PR {pr} · QRS {:.0} ms · QT {:.0} ms · axis {:.0}° · muscle short of blood {:.0} %", n.rate_bpm, n.qrs_ms, n.qt_ms, n.axis_deg, 100.0 * e.muscle_short);
    text(out, x0, y0 + height + 26.0, 15.0, INK, "", &line);
    let st: Vec<String> = LEADS.iter().zip(n.st_mv).map(|(l, v)| format!("{l} {v:+.2}")).collect();
    text(out, x0, y0 + height + 48.0, 13.0, SOFT, "", &format!("ST, mV: {}", st.join("  ")));
    let mut more = format!("Calculated on a simplified heart. Conduction tissue with a closed artery: {}", if e.at_risk.is_empty() { "none".to_string() } else { e.at_risk.iter().filter_map(|k| network.part(k)).map(|p| p.name).collect::<Vec<_>>().join(", ") });
    for v in &e.valves {
        let _ = write!(more, " · {}: {:.1} cm², mean gradient {:.0} mmHg", v.valve, v.area_cm2, v.mean_mmhg);
    }
    text(out, x0, y0 + height + 68.0, 13.0, SOFT, "", &more);
    reasons(out, &e.why, 1060.0, 90.0, 62);
}

fn eye_page(out: &mut String, state: &State, e: &eye::Effect) {
    let w = Window { width: 640.0, height: 560.0, letters: 11.0, view: View::Whole };
    for (i, layer) in [Layer::Supply, Layer::Signal].into_iter().enumerate() {
        let (x, y) = (30.0, 80.0 + 600.0 * i as f32);
        text(out, x, y, 16.0, SOFT, "", &format!("{} (left side of the person on the left)", layer.name()));
        draw_map(out, state, &e.left, layer, w, (x, y + 10.0));
    }
    let p = Window { width: 340.0, height: 330.0, letters: 11.0, view: View::Whole };
    text(out, 700.0, 460.0, 16.0, SOFT, "", "Pupil");
    draw_map(out, state, &e.left, Layer::Pupil, p, (700.0, 470.0));
    // Fields as the person sees them: left eye on the left.
    for (slot, eye) in [1usize, 0].into_iter().enumerate() {
        let (cx, cy, k) = (840.0 + 330.0 * slot as f32, 260.0, 1.55);
        text(out, cx - 40.0, 90.0, 15.0, INK, "", ["Right eye", "Left eye"][eye]);
        let field = &e.fields[eye];
        let mut outline = String::new();
        for d in 0..72 {
            let a = f64::from(d) * 5f64.to_radians();
            let r = natural_limit_deg(eye::EYES[eye], a);
            let _ = write!(outline, "{:.1},{:.1} ", cx + (r * a.cos()) as f32 * k, cy - (r * a.sin()) as f32 * k);
        }
        let _ = writeln!(out, r##"<polygon points="{outline}" fill="#f4f1e6" stroke="{SOFT}"/>"##);
        let s = 2.0;
        for iy in -36..=36 {
            for ix in -50..=50 {
                let (x, y) = (f64::from(ix) * s, f64::from(iy) * s);
                let v = evaluate_field(field, x, y, 0.0);
                if v.in_field && v.transmission < 0.97 {
                    let _ = writeln!(out, r##"<rect x="{:.1}" y="{:.1}" width="3.2" height="3.2" fill="#30343c" opacity="{:.2}"/>"##, cx + x as f32 * k - 1.6, cy - y as f32 * k - 1.6, 1.0 - v.transmission);
                }
            }
        }
        let _ = writeln!(out, r##"<path d="M{} {cy}h8m-4 -4v8" stroke="#c8433c" stroke-width="1.5"/>"##, cx - 4.0);
    }
    let pupils = &e.pupils;
    let mut y = 500.0;
    text(out, 1080.0, y, 15.0, INK, "", "Reaction to light, 0 to 1");
    for (i, name) in ["Light in the right eye", "Light in the left eye"].iter().enumerate() {
        y += 20.0;
        text(out, 1080.0, y, 13.0, INK, "", &format!("{name}: right pupil {:.2}, left pupil {:.2}", pupils.reaction[i][0], pupils.reaction[i][1]));
    }
    y += 20.0;
    let weaker = pupils.weaker.map_or("Both eyes send the same light signal.".to_string(), |(eye, gap)| format!("The {} eye sends {:.0} % less light signal.", ["right", "left"][eye], gap * 100.0));
    text(out, 1080.0, y, 13.0, INK, "", &weaker);
    reasons(out, &e.why, 700.0, 850.0, 92);
}

fn page(state: &State) -> String {
    let mut body = String::new();
    let title: Vec<String> = state.faults.iter().map(|(k, f)| {
        let what = match f {
            Fault::Blocked => "blocked".to_string(),
            Fault::Narrowed(p) => format!("narrowed by {p} %"),
            Fault::Weakened(p) => format!("{p} % lost"),
            Fault::Delayed(ms) => format!("{ms} ms late"),
            Fault::Dropping => "loses beats".to_string(),
        };
        format!("{}: {what}", state.network().part(k).map_or(*k, |p| p.name))
    }).collect();
    let title = if title.is_empty() { "Nothing blocked".to_string() } else { title.join(", ") };
    text(&mut body, 30.0, 42.0, 24.0, INK, r#"font-weight="600""#, &title);
    text(&mut body, 1060.0, 42.0, 12.0, SOFT, "", &state.to_text());
    match effect(state) {
        Effect::Heart(e) => heart_page(&mut body, state, &e),
        Effect::Eye(e) => eye_page(&mut body, state, &e),
    }
    format!("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 1520 1290\" width=\"1520\" height=\"1290\" font-family=\"DejaVu Sans, Arial, sans-serif\">\n<rect width=\"1520\" height=\"1290\" fill=\"white\"/>\n{body}</svg>\n")
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let dir = args.next().ok_or("usage: sheets OUT_DIR [STATE ...]")?;
    let mut states: Vec<String> = args.collect();
    if states.is_empty() {
        states = [Organ::Heart, Organ::Eye].map(|o| State::healthy(o).to_text()).to_vec();
        states.extend(["heart.rca-prox_x", "eye.tract-l_x"].map(String::from));
    }
    std::fs::create_dir_all(&dir)?;
    for s in states {
        let state = State::parse(&s).ok_or_else(|| format!("unknown state {s}"))?;
        let path = format!("{dir}/{}.svg", state.to_text());
        std::fs::write(&path, page(&state))?;
        println!("{path}");
    }
    Ok(())
}
