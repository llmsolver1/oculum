//! Inspector notes keyed to anatomical names in the two mesh catalogs.
use super::{Body, El, catalog, col, disclosure, lead};
use oculum_content::{Content, Text, catalogue, tr};
use serde::{Deserialize, Serialize};

/// A test on a lower-case part name. Every field that is set must hold; within a field, any
/// entry may match. An empty rule matches every name.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct NameRule {
    /// The name is one of these.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub is: Vec<String>,
    /// The name contains one of these.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub has: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub starts: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub ends: Vec<String>,
    /// The name contains none of these.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub not_has: Vec<String>,
    /// The name starts with none of these.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub not_starts: Vec<String>,
}

impl NameRule {
    pub(super) fn matches(&self, name: &str) -> bool {
        let any = |list: &[String], test: &dyn Fn(&str) -> bool| list.is_empty() || list.iter().any(|s| test(s));
        let none = |list: &[String], test: &dyn Fn(&str) -> bool| !list.iter().any(|s| test(s));
        any(&self.is, &|s| name == s)
            && any(&self.has, &|s| name.contains(s))
            && any(&self.starts, &|s| name.starts_with(s))
            && any(&self.ends, &|s| name.ends_with(s))
            && none(&self.not_has, &|s| name.contains(s))
            && none(&self.not_starts, &|s| name.starts_with(s))
    }
}

/// A kind of study note (section `notes_sets`): the titles of its sections, in order, and how
/// a part name is trimmed before matching.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct NoteSetDef {
    pub key: String,
    pub titles: Vec<Text>,
    /// Suffixes dropped from the name before matching (`" muscle"`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub strip_suffix: Vec<String>,
}

impl Content for NoteSetDef {
    const SECTION: &'static str = "notes_sets";
    fn key(&self) -> &str {
        &self.key
    }
}

/// Study notes for the parts of one layer whose names match (section `notes_parts`). The first
/// matching item in pack order wins, so specific items go before general ones.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct NoteDef {
    pub key: String,
    /// Key of its [`NoteSetDef`]; `notes` follow that set's titles.
    pub set: String,
    /// Catalogue layer of the parts it describes.
    pub layer: usize,
    /// Match the full name; by default a leading "left " or "right " is ignored.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub sided: bool,
    /// Exact (lower-case) names.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub is: Vec<String>,
    /// Name patterns; any one may match.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rules: Vec<NameRule>,
    pub notes: Vec<Text>,
}

impl Content for NoteDef {
    const SECTION: &'static str = "notes_parts";
    fn key(&self) -> &str {
        &self.key
    }
}

impl NoteDef {
    fn matches(&self, name: &str) -> bool {
        self.is.iter().any(|n| n == name) || self.rules.iter().any(|r| r.matches(name))
    }
}

type Section = (&'static str, u8, &'static str);

/// The two mesh catalogues are immutable. Resolve ordered name rules once per registry version.
struct PartNotes(Vec<Option<Vec<Section>>>);

fn part_notes() -> &'static PartNotes {
    oculum_content::derive(|_| {
        PartNotes(
            catalog()
                .parts
                .iter()
                .map(|p| note_sections(p.layer, &p.name))
                .collect(),
        )
    })
}

pub(super) fn sections(b: &Body, i: usize) -> Option<El> {
    let notes = part_notes().0.get(i)?.as_ref()?;
    let list = col().w_full().gap(6.0);
    Some(notes.iter().copied().fold(list, |list, (title, bit, text)| {
        list.child(disclosure(b, bit, title, lead(text)))
    }))
}

/// The study-note sections for a part on `layer` named `name`: (title, disclosure bit, text).
/// The first `notes_parts` item of that layer whose rule matches supplies the notes.
fn note_sections(layer: usize, name: &str) -> Option<Vec<Section>> {
    let full = name.to_ascii_lowercase();
    let paired = full
        .strip_prefix("left ")
        .or_else(|| full.strip_prefix("right "))
        .unwrap_or(&full);
    let sets = catalogue::<NoteSetDef>();
    let (set, item) = catalogue::<NoteDef>()
        .iter()
        .filter(|n| n.layer == layer)
        .find_map(|n| {
            let set = sets.get(&n.set)?;
            let name = if n.sided { full.as_str() } else { paired };
            let name = set
                .strip_suffix
                .iter()
                .find_map(|s| name.strip_suffix(s.as_str()))
                .unwrap_or(name);
            n.matches(name).then_some((set, n))
        })?;
    if !(2..=6).contains(&set.titles.len()) || item.notes.len() != set.titles.len() {
        return None;
    }
    let last = set.titles.len() - 1;
    Some(
        set.titles
            .iter()
            .zip(&item.notes)
            .enumerate()
            .map(|(i, (title, note))| (tr(title), bit(i, last), tr(note)))
            .collect(),
    )
}

/// Disclosure bit of section `i` of `last + 1`: the first sections take 1, 8, 16, 32 and 64 in
/// turn and the last always 128, so the same slot of every kind of note opens together.
fn bit(i: usize, last: usize) -> u8 {
    if i == last {
        128
    } else {
        [1, 8, 16, 32, 64].get(i).copied().unwrap_or(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_notes_pack_loads_cleanly() {
        assert_eq!(oculum_content::Registry::embedded().check(), vec![]);
        let (sets, items) = (catalogue::<NoteSetDef>(), catalogue::<NoteDef>());
        assert!(sets.errors().is_empty(), "{:?}", sets.errors());
        assert!(items.errors().is_empty(), "{:?}", items.errors());
        assert_eq!(sets.len(), 4);
        assert_eq!(items.len(), 121);
        assert_eq!(part_notes().0.iter().flatten().count(), 693);
        for s in sets {
            assert!(
                (2..=6).contains(&s.titles.len()),
                "{}: disclosure bits cover 2–6 sections",
                s.key
            );
        }
        for n in items {
            let set = sets
                .get(&n.set)
                .unwrap_or_else(|| panic!("{}: no set {}", n.key, n.set));
            assert_eq!(n.notes.len(), set.titles.len(), "{}", n.key);
            assert!(!n.is.is_empty() || !n.rules.is_empty(), "{} matches nothing", n.key);
            assert!(
                !n.rules.contains(&NameRule::default()),
                "{}: an empty rule matches every name",
                n.key
            );
        }
    }

    /// Specific notes come before general ones, laterality only counts for the heart, and each
    /// slot keeps its disclosure bit.
    #[test]
    fn the_first_matching_note_wins() {
        let titles = |layer, name| note_sections(layer, name).map(|s| s.iter().map(|x| (x.0, x.1)).collect::<Vec<_>>());
        assert_eq!(
            titles(0, "Sacrum").unwrap(),
            [
                ("APPLIED ANATOMY", 1),
                ("FRACTURES", 8),
                ("PITFALLS", 16),
                ("ASSOCIATED INJURIES", 32),
                ("IMAGING", 64),
                ("CLINICAL PEARLS", 128)
            ]
        );
        assert_eq!(
            titles(1, "Left deltoid muscle").unwrap(),
            [("APPLIED ANATOMY", 1), ("ACTION", 8), ("INNERVATION", 128)]
        );
        assert_eq!(titles(0, "Mandible").unwrap()[1], ("LANDMARKS & RELATIONS", 8));
        assert_eq!(titles(9, "Left kidney").unwrap()[1], ("RELATIONS", 8));
        assert_ne!(note_sections(0, "First rib"), note_sections(0, "Fifth rib"));
        assert!(note_sections(0, "Fifth rib").is_some() && note_sections(0, "Costal cartilage of fifth rib").is_none());
        assert_ne!(note_sections(5, "Left ventricle"), note_sections(5, "Right ventricle"));
        assert_eq!(note_sections(6, "Left hippocampus"), note_sections(6, "Hippocampus"));
        assert!(note_sections(1, "Sacrum").is_none(), "notes belong to one layer");
        assert_ne!(note_sections(1, "Supraspinatus"), note_sections(1, "Infraspinatus"));
    }
}
