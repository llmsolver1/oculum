//! Bundled text: sources and credits (assembled from the licence notes shipped with each asset
//! family) and the OCULUM reference reader.
//!
//! Parsing is pure and unit-tested. Only the selected section is laid out, so long documents
//! never block first paint.

use std::sync::OnceLock;

use oculum_content::{Registry, derive, registry};

/// Markdown remains alongside the assets. The build script embeds each file named by a
/// licence. Read in registry order so the sheet follows the installed packs.
const NOTES: &[(&str, &str, &str)] = include!(concat!(env!("OUT_DIR"), "/notices.rs"));

pub fn credits_title() -> &'static str {
    let reg = registry();
    reg.pack("credits").and_then(|p| p.title.as_ref()).map_or("credits", |t| reg.text(t))
}

/// (pack, file, title for a licence text, which has none of its own)
fn credit_notes(reg: &Registry) -> impl Iterator<Item = (&str, &str, Option<String>)> {
    // Several licences can share a note (the radiograph collection, for example).
    let mut seen = std::collections::BTreeSet::new();
    reg.licences()
        .flat_map(|(id, licence)| licence.files.iter().map(move |file| (id.as_str(), file.as_str(), licence)))
        .filter(|(_, file, _)| file.ends_with(".md") || file.ends_with(".txt"))
        .filter(move |&(id, file, _)| seen.insert((id, file)))
        .map(|(id, file, licence)| {
            let name = licence.spdx.trim_start_matches("LicenseRef-").replace('-', " ");
            let title = file.ends_with(".txt").then(|| format!("{name} licence · {}", licence.attribution));
            (id, file, title)
        })
}

fn credits_sources(reg: &Registry) -> Vec<String> {
    credit_notes(reg)
        .filter_map(|(id, file, title)| {
            let note = NOTES.iter().find(|n| (n.0, n.1) == (id, file))?.2;
            Some(title.map_or_else(|| note.to_string(), |t| format!("# {t}\n\n{note}")))
        })
        .collect()
}

/// One credits document from the per-family notes: each note's `#` title becomes a section,
/// its own sections become headings and table rows become bullets.
pub fn credits_markdown(notes: &[String]) -> String {
    let mut out = format!("# {}\n\n", credits_title());
    for note in notes {
        let mut in_bullet = false;
        for line in note.lines() {
            let trimmed = line.trim();
            // Wrapped bullet text continues the bullet.
            if in_bullet && line.starts_with("  ") && !trimmed.is_empty() {
                out.pop();
                out.push(' ');
                out.push_str(trimmed);
                out.push('\n');
                continue;
            }
            in_bullet = trimmed.starts_with("* ") || trimmed.starts_with("- ");
            if let Some(rest) = line.strip_prefix("# ") {
                out.push_str("## ");
                out.push_str(rest);
            } else if let Some(rest) = line.strip_prefix("## ").or_else(|| line.strip_prefix("### ")) {
                out.push_str("### ");
                out.push_str(rest);
            } else if let Some(row) = trimmed.strip_prefix('|') {
                let cells: Vec<&str> = row.trim_end_matches('|').split('|').map(str::trim).collect();
                if cells.iter().all(|c| c.chars().all(|ch| matches!(ch, '-' | ':' | ' '))) {
                    continue;
                }
                out.push_str("- ");
                out.push_str(&cells.join(" · "));
            } else if let Some(rest) = trimmed.strip_prefix("* ") {
                out.push_str("- ");
                out.push_str(rest);
            } else {
                out.push_str(line);
            }
            out.push('\n');
        }
        out.push('\n');
    }
    out
}
pub const READER_SOURCE: &str = include_str!("../../assets/content/reader.md");

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Block {
    Heading(String),
    Para(String),
    Bullet(String),
}

#[derive(Clone, Debug)]
pub struct Section {
    pub title: String,
    pub blocks: Vec<Block>,
}

/// Strip lightweight markdown decoration from a line for readable in-app rendering.
pub fn clean_inline(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        match chars[i] {
            '[' => {
                // `[label](url)` → "label"
                if let Some(close) = chars[i + 1..].iter().position(|&c| c == ']') {
                    let label_end = i + 1 + close;
                    if label_end + 1 < chars.len() && chars[label_end + 1] == '(' {
                        if let Some(paren) = chars[label_end + 2..].iter().position(|&c| c == ')') {
                            out.extend(&chars[i + 1..label_end]);
                            i = label_end + 2 + paren + 1;
                            continue;
                        }
                    }
                }
                out.push(chars[i]);
                i += 1;
            }
            '*' | '`' => {
                i += 1;
            }
            '&' => {
                // Decode the few HTML entities present in the credits transcript.
                let rest: String = chars[i..].iter().take(8).collect();
                if rest.starts_with("&nbsp;") {
                    out.push(' ');
                    i += 6;
                } else if rest.starts_with("&amp;") {
                    out.push('&');
                    i += 5;
                } else {
                    out.push('&');
                    i += 1;
                }
            }
            c => {
                out.push(c);
                i += 1;
            }
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Parse a Markdown document into `##` sections of headings, paragraphs and bullets.
pub fn parse_sections(source: &str) -> Vec<Section> {
    let mut sections: Vec<Section> = Vec::new();
    let mut current = Section { title: "Overview".to_string(), blocks: Vec::new() };
    let mut paragraph: Vec<String> = Vec::new();
    let mut title: Option<String> = None;
    let flush_para = |paragraph: &mut Vec<String>, blocks: &mut Vec<Block>| {
        if !paragraph.is_empty() {
            let joined = clean_inline(&paragraph.join(" "));
            paragraph.clear();
            if !joined.is_empty() {
                blocks.push(Block::Para(joined));
            }
        }
    };
    for raw in source.lines() {
        let line = raw.trim_end();
        if let Some(rest) = line.strip_prefix("# ") {
            title = Some(clean_inline(rest));
        } else if let Some(rest) = line.strip_prefix("## ") {
            flush_para(&mut paragraph, &mut current.blocks);
            if !current.blocks.is_empty() || current.title != "Overview" {
                sections.push(current);
            }
            current = Section { title: clean_inline(rest), blocks: Vec::new() };
        } else if let Some(rest) = line.strip_prefix("### ") {
            flush_para(&mut paragraph, &mut current.blocks);
            current.blocks.push(Block::Heading(clean_inline(rest)));
        } else if line.trim().is_empty() {
            flush_para(&mut paragraph, &mut current.blocks);
        } else if let Some(rest) = line.strip_prefix("- ") {
            flush_para(&mut paragraph, &mut current.blocks);
            let text = clean_inline(rest);
            if !text.is_empty() {
                current.blocks.push(Block::Bullet(text));
            }
        } else {
            paragraph.push(line.trim().to_string());
        }
    }
    flush_para(&mut paragraph, &mut current.blocks);
    if !current.blocks.is_empty() {
        sections.push(current);
    }
    if let Some(t) = title {
        if let Some(first) = sections.first_mut() {
            if first.title == "Overview" {
                first.title = "Overview".to_string();
                let _ = t;
            }
        }
    }
    sections
}

struct Credits(Vec<Section>);

pub fn credits_sections() -> &'static [Section] {
    &derive(|reg| Credits(parse_sections(&credits_markdown(&credits_sources(reg))))).0
}

pub fn reader_sections() -> &'static [Section] {
    static CELL: OnceLock<Vec<Section>> = OnceLock::new();
    CELL.get_or_init(|| parse_sections(READER_SOURCE))
}

pub fn credits_section_index(needle: &str) -> usize {
    let lower = needle.to_ascii_lowercase();
    credits_sections()
        .iter()
        .position(|s| s.title.to_ascii_lowercase().contains(&lower))
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn credits_cover_every_bundled_asset_family() {
        let sections = credits_sections();
        let reg = Registry::embedded();
        let errors = reg.check();
        assert!(errors.is_empty(), "{errors:?}");
        let listed = credit_notes(&reg).count();
        assert_eq!(credits_title(), "Sources and credits");
        assert_eq!(credits_sources(&reg).len(), listed, "unresolved licence notes");
        assert_eq!(sections.len(), listed, "one section per licence note");
        assert!(sections.len() >= 12);
        let titles: Vec<&str> = sections.iter().map(|s| s.title.as_str()).collect();
        for needle in [
            "Anatomy data: sources",
            "Detailed anatomy",
            "Skin maps, female pelvis",
            "Regional anatomy archive",
            "Regional specimens",
            "Bundled interface fonts",
            "Vision clinic",
            "Missing spot",
            "3D Slicer licence · The Brigham and Women's Hospital, Inc.",
        ] {
            assert!(titles.iter().any(|t| t.contains(needle)), "missing `{needle}` in {titles:?}");
        }
        let text: String = sections
            .iter()
            .flat_map(|s| &s.blocks)
            .map(|b| match b {
                Block::Para(t) | Block::Bullet(t) | Block::Heading(t) => t.as_str(),
            })
            .collect::<Vec<_>>()
            .join(" ");
        for licence in ["CC BY 4.0", "CC BY-SA 4.0", "OFL"] {
            assert!(text.contains(licence), "{licence}");
        }
        // The knee model's licence has to go with it, from its first to its last paragraph.
        for passage in ["The Software here is the SPL Knee Atlas", "PART A. CONTRIBUTION AGREEMENT", "PART B. DOWNLOADING AGREEMENT", "PART C. MISCELLANEOUS"] {
            assert!(text.to_uppercase().contains(&passage.to_uppercase()), "{passage}");
        }
        // Wrapped bullets are joined, so no bullet starts mid-sentence.
        assert!(text.contains("Z-Anatomy, the libre 3D atlas of anatomy, Gauthier Kervyn"));
    }

    #[test]
    fn inline_cleanup_strips_links_and_decoration() {
        assert_eq!(clean_inline("[CC BY 4.0](https://creativecommons.org/licenses/by/4.0/)"), "CC BY 4.0");
        assert_eq!(clean_inline("**BodyParts3D**, `CC BY 4.0` &nbsp; ok"), "BodyParts3D, CC BY 4.0 ok");
    }

    #[test]
    fn reader_has_overview_and_chapters() {
        let sections = reader_sections();
        assert!(sections.len() >= 7);
        assert!(sections.iter().any(|s| s.title.contains("Source and credits")));
    }
}
