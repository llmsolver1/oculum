//! The anatomy path, built from the `learning` pack once per content version. Cards name
//! catalogue meshes by id, so a change in the catalogue's display spelling also reaches search
//! and grading.
use super::{Card, SYSTEMS, catalog};
use oculum_content::{Content, Registry, Text, catalogue, derive};
use serde::Deserialize;
use std::collections::HashMap;

/// A group of units on the path map (pack section `learning_sections`).
#[derive(Clone, Debug, serde::Serialize, Deserialize)]
pub(super) struct SectionDef {
    pub key: String,
    pub title: Text,
}

impl Content for SectionDef {
    const SECTION: &'static str = "learning_sections";
    fn key(&self) -> &str {
        &self.key
    }
}

/// One unit of the anatomy path (pack section `learning_units`) with its lessons in order.
#[derive(Clone, Debug, serde::Serialize, Deserialize)]
pub(super) struct UnitDef {
    pub key: String,
    /// Key of its [`SectionDef`].
    pub section: String,
    /// Position in the classic body systems (`SYSTEMS`), which choose the layers shown.
    pub system: usize,
    pub title: Text,
    pub lessons: Vec<LessonDef>,
}

impl Content for UnitDef {
    const SECTION: &'static str = "learning_units";
    fn key(&self) -> &str {
        &self.key
    }
}

/// A lesson: four or five structures shown, named and located together.
#[derive(Clone, Debug, serde::Serialize, Deserialize)]
pub(super) struct LessonDef {
    /// Stable across edits and unique across units: forms the progress key with `part`.
    pub key: String,
    pub title: Text,
    /// Explanation for every card that has none of its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fact: Option<Text>,
    pub cards: Vec<CardDef>,
}

/// One structure to find. Its label is the catalogue name of `part`, so search and grading
/// follow the catalogue's spelling.
#[derive(Clone, Debug, serde::Serialize, Deserialize)]
pub(super) struct CardDef {
    /// Catalogue id of the mesh (`"ZA-0-134"`).
    pub part: String,
    /// Where to look.
    pub cue: Text,
    /// What it does; defaults to the lesson's shared explanation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fact: Option<Text>,
}

/// A map section: its title and the (one-based) units it spans.
pub(super) struct Section {
    pub title: &'static str,
    pub first: usize,
    pub last: usize,
}

pub(super) struct Topic {
    pub unit: usize,
    pub group: &'static str,
    pub title: &'static str,
    pub system: usize,
    pub ids: Vec<usize>,
    pub cards: Vec<Card>,
    pub search: String,
}

struct Curriculum {
    sections: Vec<Section>,
    path: Vec<Topic>,
}

/// The map sections in pack order. A section without units is left out.
pub(super) fn sections() -> &'static [Section] {
    &curriculum().sections
}

/// Every lesson that can be shown, in path order.
pub(super) fn path() -> &'static [Topic] {
    &curriculum().path
}

pub(super) fn units() -> impl Iterator<Item = (usize, &'static Topic)> {
    let path = path();
    path.iter()
        .enumerate()
        .filter(move |(i, l)| *i == 0 || path[i - 1].unit != l.unit)
}

fn curriculum() -> &'static Curriculum {
    derive(|reg| {
        let units = catalogue::<UnitDef>();
        let path = build_path(reg, units.items());
        let sections = catalogue::<SectionDef>()
            .iter()
            .filter_map(|s| {
                let mut members =
                    (1..=units.len()).filter(|&n| units.items()[n - 1].section == s.key);
                let first = members.next()?;
                Some(Section {
                    title: reg.text(&s.title),
                    first,
                    last: members.last().unwrap_or(first),
                })
            })
            .collect();
        Curriculum { sections, path }
    })
}

fn build_path(reg: &'static Registry, units: &'static [UnitDef]) -> Vec<Topic> {
    let ids = catalog()
        .parts
        .iter()
        .enumerate()
        .map(|(i, p)| (p.id.as_str(), i))
        .collect();
    units
        .iter()
        .enumerate()
        .flat_map(|(i, unit)| unit.lessons.iter().map(move |lesson| (i + 1, unit, lesson)))
        .filter_map(|(n, unit, lesson)| topic(reg, &ids, n, unit, lesson))
        .collect()
}

fn topic(
    reg: &'static Registry,
    ids: &HashMap<&str, usize>,
    unit: usize,
    def: &'static UnitDef,
    lesson: &'static LessonDef,
) -> Option<Topic> {
    if lesson.cards.is_empty() || def.system >= SYSTEMS.len() {
        return None;
    }
    let meshes = lesson
        .cards
        .iter()
        .map(|c| ids.get(c.part.as_str()).copied())
        .collect::<Option<Vec<_>>>()?;
    let parts = &catalog().parts;
    let shared = lesson.fact.as_ref().map_or("", |t| reg.text(t));
    let cards: Vec<Card> = lesson
        .cards
        .iter()
        .zip(&meshes)
        .map(|(c, &i)| Card {
            key: format!("{}/{}", lesson.key, c.part),
            name: parts[i].name.as_str(),
            cue: reg.text(&c.cue),
            fact: c.fact.as_ref().map_or(shared, |t| reg.text(t)),
        })
        .collect();
    let (group, title) = (reg.text(&def.title), reg.text(&lesson.title));
    let names = cards.iter().map(|c| c.name).collect::<Vec<_>>().join(" ");
    Some(Topic {
        unit,
        group,
        title,
        system: def.system,
        ids: meshes,
        cards,
        search: format!("{group} {title} {names}").to_lowercase(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn units_sections_and_lessons_resolve_in_order() {
        let groups = catalogue::<SectionDef>();
        let units = catalogue::<UnitDef>();
        assert!(groups.errors().is_empty(), "{:?}", groups.errors());
        assert!(units.errors().is_empty(), "{:?}", units.errors());
        assert!(groups.len() >= 6);
        assert_eq!(sections().len(), groups.len());
        assert!(units.len() >= 25);
        let mut next = 1;
        for (def, section) in groups.iter().zip(sections()) {
            assert_eq!(section.first, next);
            for unit in &units.items()[section.first - 1..section.last] {
                assert_eq!(unit.section, def.key);
            }
            next = section.last + 1;
        }
        assert_eq!(next, units.len() + 1);
        let mut keys = std::collections::HashSet::new();
        for unit in units {
            assert!(unit.system < SYSTEMS.len());
            assert!(!unit.lessons.is_empty());
            for lesson in &unit.lessons {
                assert!(keys.insert(&lesson.key));
                assert!(
                    lesson
                        .cards
                        .iter()
                        .all(|c| c.fact.is_some() || lesson.fact.is_some())
                );
            }
        }
        assert_eq!(keys.len(), path().len(), "a lesson failed to resolve");
    }

    #[test]
    fn reordering_cards_and_appending_a_lesson_preserves_progress() {
        use super::super::{Learning, Name, Task};
        let mut learning = Learning::default();
        learning.record(
            Task {
                lesson: 0,
                index: 0,
                stage: Name,
            },
            true,
        );
        let mut units = catalogue::<UnitDef>().items().to_vec();
        let mut extra = units[0].lessons[0].clone();
        extra.key = "additional-practice".into();
        units[0].lessons[0].cards.reverse();
        units[0].lessons.reverse();
        units.last_mut().unwrap().lessons.push(extra);
        let edited = build_path(oculum_content::registry(), units.leak());
        assert_eq!(edited.len(), path().len() + 1);
        let original = &edited[catalogue::<UnitDef>().items()[0].lessons.len() - 1];
        let moved = original.cards.last().unwrap();
        assert!(learning.progress[&moved.key].named);
        let added = &edited.last().unwrap().cards[0];
        assert_eq!(added.name, moved.name);
        assert!(!learning.progress.contains_key(&added.key));
    }
}
