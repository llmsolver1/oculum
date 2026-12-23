//! Pure cross-atlas search index: modes, sheets, systems, eye structures, body structures,
//! guides, tour steps and saved moments. Ranking is deterministic and unit-tested.

use crate::state::{AppState, Mode, tour_steps};
use oculum_core::structures;

use super::SheetKind;

#[derive(Clone, Debug, PartialEq)]
pub enum Hit {
    Mode(Mode),
    BodyAtlas,
    Sheet(SheetKind),
    System(usize),
    EyeStructure(&'static str),
    BodyPart(usize),
    /// A step of a guide.
    Guide(usize, usize),
    Tour(usize),
    OpenSaved(usize),
}

#[derive(Clone, Debug, PartialEq)]
pub struct SearchHit {
    pub title: String,
    pub subtitle: String,
    pub hit: Hit,
}

struct StaticEntry {
    title: &'static str,
    subtitle: &'static str,
    hit: Hit,
}

fn static_entries() -> Vec<StaticEntry> {
    let mut entries = vec![
        StaticEntry { title: "Body atlas", subtitle: "Whole-body reference · systems", hit: Hit::BodyAtlas },
        StaticEntry { title: "Eye atlas", subtitle: "Procedural 24 mm eye · 3D / 2D", hit: Hit::Mode(Mode::Atlas) },
        StaticEntry { title: "Vision Lab", subtitle: "Perimetry maps · first-person scene", hit: Hit::Mode(Mode::Vision) },
        StaticEntry { title: "Case dossier", subtitle: "Timeline · hypotheses · red flags", hit: Hit::Mode(Mode::Case) },
        StaticEntry { title: "Optics lab", subtitle: "Snell ray tracing · blur preview", hit: Hit::Mode(Mode::Optics) },
        StaticEntry { title: "Differential", subtitle: "Visual decision tree", hit: Hit::Mode(Mode::Decision) },
        StaticEntry { title: "Flashes", subtitle: "Mechanism simulation", hit: Hit::Mode(Mode::Flashes) },
        StaticEntry { title: "Simulation", subtitle: "Interactive eye simulation", hit: Hit::Mode(Mode::Simulation) },
        StaticEntry { title: "Help — How to explore", subtitle: "Gestures · zoom · layers", hit: Hit::Sheet(SheetKind::Help) },
        StaticEntry { title: "Controls and shortcuts", subtitle: "Keys · mouse · touch", hit: Hit::Sheet(SheetKind::Controls) },
        StaticEntry { title: "Graphics", subtitle: "Low / Balanced / High · heavy mode", hit: Hit::Sheet(SheetKind::Graphics) },
        StaticEntry { title: "About and credits", subtitle: "Sources · licenses · attribution", hit: Hit::Sheet(SheetKind::Credits) },
        StaticEntry { title: "Reference reader", subtitle: "Overview · systems · limits", hit: Hit::Sheet(SheetKind::Reader) },
        StaticEntry { title: "Explore journeys", subtitle: "Guided tour · learning · plates", hit: Hit::Sheet(SheetKind::Explore) },
        StaticEntry { title: "Saved moments", subtitle: "Restore a saved view", hit: Hit::Sheet(SheetKind::Saved) },
        StaticEntry { title: "Reference body", subtitle: "Body · Eye · MR-Eye · pelvis", hit: Hit::Sheet(SheetKind::Reference) },
        StaticEntry { title: "About this model", subtitle: "Scope · what moves · limits", hit: Hit::Sheet(SheetKind::About) },
        StaticEntry { title: "Offline copy", subtitle: "Save the whole atlas in this browser", hit: Hit::Sheet(SheetKind::Blocks) },
    ];
    for (i, s) in crate::body::shell_systems().iter().enumerate() {
        entries.push(StaticEntry {
            title: s.0,
            subtitle: "Body system",
            hit: Hit::System(i),
        });
    }
    for (i, step) in tour_steps().iter().enumerate() {
        entries.push(StaticEntry {
            title: step.title,
            subtitle: "Guided journey",
            hit: Hit::Tour(i),
        });
    }
    entries
}

fn score(title: &str, subtitle: &str, q: &str) -> Option<(u8, usize)> {
    let t = title.to_ascii_lowercase();
    let s = subtitle.to_ascii_lowercase();
    if t == q {
        Some((0, title.len()))
    } else if t.starts_with(q) {
        Some((1, title.len()))
    } else if t.contains(q) {
        Some((2, title.len()))
    } else if s.contains(q) {
        Some((3, title.len()))
    } else {
        None
    }
}

/// Deterministic ranked search. An empty query returns quick destinations.
pub fn search(s: &AppState, query: &str) -> Vec<SearchHit> {
    let q = query.trim().to_ascii_lowercase();
    let mut ranked: Vec<((u8, usize), SearchHit)> = Vec::new();
    if q.is_empty() {
        let quick = [
            "Body atlas",
            "Eye atlas",
            "Vision Lab",
            "Case dossier",
            "Optics lab",
            "Help — How to explore",
            "About and credits",
            "Explore journeys",
            "Plates",
            "Reference reader",
        ];
        for e in static_entries() {
            if quick.iter().any(|name| name.eq_ignore_ascii_case(e.title)) {
                ranked.push(((0, e.title.len()), SearchHit {
                    title: e.title.to_string(),
                    subtitle: e.subtitle.to_string(),
                    hit: e.hit,
                }));
            }
        }
        return ranked.into_iter().map(|(_, h)| h).collect();
    }

    for e in static_entries() {
        if let Some(rank) = score(e.title, e.subtitle, &q) {
            ranked.push((rank, SearchHit {
                title: e.title.to_string(),
                subtitle: e.subtitle.to_string(),
                hit: e.hit,
            }));
        }
    }
    // Body structures (catalog: BodyParts3D, Z-Anatomy detail, MR-Eye, extras).
    for (idx, name, subtitle) in crate::body::search_catalog(&q, 14, s.body.variant) {
        // Same ranking as every other source: exact, prefix, substring.
        let rank = score(&name, "", &q).unwrap_or((2, name.len()));
        ranked.push((rank, SearchHit { title: name, subtitle, hit: Hit::BodyPart(idx) }));
    }
    // Guides, such as an operation step by step.
    for (chain, level, title, subtitle) in crate::body::find_guides(&q) {
        let rank = score(&title, "", &q).unwrap_or((2, title.len()));
        ranked.push((rank, SearchHit { title, subtitle, hit: Hit::Guide(chain, level) }));
    }
    // Eye structures.
    for st in structures().iter() {
        if let Some(rank) = score(st.name, st.id, &q) {
            ranked.push((rank, SearchHit {
                title: st.name.to_string(),
                subtitle: format!("Eye atlas · {}", st.id),
                hit: Hit::EyeStructure(st.id),
            }));
        }
    }
    // Saved moments.
    for (i, m) in s.ui.saved.iter().enumerate() {
        if let Some(rank) = score(&m.title, &m.detail, &q) {
            ranked.push((rank, SearchHit {
                title: m.title.clone(),
                subtitle: format!("Saved moment · {}", m.subtitle()),
                hit: Hit::OpenSaved(i),
            }));
        }
    }
    ranked.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.title.len().cmp(&b.1.title.len())).then_with(|| a.1.title.cmp(&b.1.title)));
    // Keep groups varied but bounded.
    let mut out: Vec<SearchHit> = Vec::new();
    let mut body_count = 0;
    for (rank, hit) in ranked {
        if matches!(hit.hit, Hit::BodyPart(_)) {
            if body_count >= 8 {
                continue;
            }
            body_count += 1;
        }
        let _ = rank;
        if !out.iter().any(|h| h.title == hit.title && h.subtitle == hit.subtitle) {
            out.push(hit);
        }
        if out.len() >= 26 {
            break;
        }
    }
    out
}

/// Execute a search result. Returns true if the sheet can close.
pub fn activate(s: &mut AppState, hit: Hit) -> bool {
    match hit {
        Hit::Mode(mode) => {
            super::activate_mode(s, mode);
            true
        }
        Hit::BodyAtlas => {
            crate::body::show_body(s);
            true
        }
        Hit::Sheet(sheet) => {
            s.ui.sheet = Some(sheet);
            true
        }
        Hit::System(index) => {
            crate::body::shell_open_system(s, index);
            true
        }
        Hit::EyeStructure(id) => {
            crate::body::open_eye(s);
            s.set_mode(Mode::Atlas);
            s.select_structure(Some(id));
            true
        }
        Hit::BodyPart(idx) => {
            crate::body::shell_open_part(s, idx);
            true
        }
        Hit::Guide(chain, level) => {
            crate::body::open_guide(s, chain, level);
            true
        }
        Hit::Tour(step) => {
            crate::body::open_eye(s);
            s.start_tour();
            s.apply_tour_step(step, false);
            true
        }
        Hit::OpenSaved(index) => {
            if let Some(m) = s.ui.saved.get(index).cloned() {
                m.restore(s);
            }
            true
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_query_returns_quick_destinations() {
        let s = AppState::new();
        let hits = search(&s, "  ");
        assert!(!hits.is_empty());
        assert!(hits.iter().any(|h| h.title == "About and credits"));
        assert!(hits.len() <= 26);
    }

    #[test]
    fn heart_query_ranks_mode_and_finds_eye_and_body() {
        let s = AppState::new();
        let hits = search(&s, "heart");
        assert!(hits.iter().any(|h| matches!(h.hit, Hit::EyeStructure("heart") | Hit::BodyPart(_))), "heart should match anatomy");
        assert!(hits.iter().any(|h| h.title.to_ascii_lowercase().contains("heart") || h.subtitle.to_ascii_lowercase().contains("heart")));
        // Deterministic ordering.
        let again = search(&s, "heart");
        assert_eq!(hits, again);
    }

    #[test]
    fn a_guide_is_found_by_its_subject_and_by_its_steps() {
        let mut s = AppState::new();
        for query in ["knee replacement", "Knee operation", "replacement knee"] {
            let hits = search(&s, query);
            assert!(matches!(hits.first().map(|h| &h.hit), Some(Hit::Guide(_, 0))), "{query}: {hits:?}");
        }
        let hits = search(&s, "tibial resection");
        let Some(step) = hits.iter().find(|h| matches!(h.hit, Hit::Guide(..))) else { panic!("{hits:?}") };
        assert!(step.title.contains("tibial") && step.subtitle.contains("Knee"), "{step:?}");
        s.body.active = false;
        assert!(activate(&mut s, step.hit.clone()));
        assert!(s.body.active);
    }

    #[test]
    fn credits_search_finds_sheet() {
        let s = AppState::new();
        let hits = search(&s, "cre");
        assert!(hits.iter().any(|h| h.hit == Hit::Sheet(SheetKind::Credits)));
    }
}
