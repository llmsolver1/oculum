//! Shared actions for the desktop rail, touch tray and reading card.
use super::*;
use oculum_content::{Content, Text, catalogue, tr};

/// Entries from any pack can combine explicit stable ids and a selector for a primary layer.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::body) struct Entry {
    key: String,
    title: Text,
    systems: Vec<String>,
    at: usize,
    #[serde(default)]
    parts: Vec<String>,
    #[serde(default)]
    terms: Vec<String>,
    layer: Option<usize>,
    variant: Option<u8>,
    pub(in crate::body) view: Option<String>,
    pub(in crate::body) summary: Option<Text>,
    jump: Option<[String; 2]>,
    pub(in crate::body) next: Option<String>,
}

impl Content for Entry {
    const SECTION: &'static str = "mesh_entries";
    fn key(&self) -> &str {
        &self.key
    }
}

impl Entry {
    fn resolve(&self) -> Vec<usize> {
        let mut ids: Vec<_> = self.parts.iter().filter_map(|id| part_index(id)).collect();
        if let Some(layer) = self.layer {
            let Some(name) = LAYERS.get(layer).map(|l|l.0) else {return ids;};
            let query=PartQuery{layers:vec![name.into()],any:self.terms.clone(),..PartQuery::default()};
            for id in select_parts(&query) {
                if !ids.contains(&id) {
                    ids.push(id);
                }
            }
        }
        ids
    }

    pub(in crate::body) fn destination(&self) -> Option<(usize, usize)> {
        let [chain, level] = self.jump.as_ref()?;
        let c = zoom::chain_index(chain)?;
        Some((c, zoom::chains()[c].levels.iter().position(|l| l.key == level)?))
    }

    pub(in crate::body) fn title(&'static self) -> &'static str { tr(&self.title) }
}

struct Entries(Vec<(&'static Entry, Vec<usize>)>);
fn studies() -> &'static Entries {
    oculum_content::derive(|_| Entries(catalogue::<Entry>().iter()
        .filter(|e| e.view.is_some() || e.summary.is_some() || e.jump.is_some() || e.next.is_some())
        .flat_map(|e| {
            // A study opens with the parts of one body.
            let ids = e.resolve();
            let mut rows = vec![(e, of_body(0, ids.clone())), (e, of_body(1, ids))];
            rows.dedup_by(|a, b| a.1 == b.1);
            rows.retain(|r| !r.1.is_empty() || e.jump.is_some());
            rows
        }).collect()))
}
pub(in crate::body) fn study(ids: &[usize]) -> Option<&'static Entry> {
    studies().0.iter().find(|(_, group)| group.as_slice() == ids).map(|(entry, _)| *entry)
}
pub(in crate::body) fn named(key: &str) -> Option<(&'static Entry, &'static [usize])> {
    studies().0.iter().find(|(e, _)| e.key == key).map(|(e, group)| (*e, group.as_slice()))
}

pub(super) fn extend(
    key: &str,
    variant: u8,
    mut rows: Vec<(String, Vec<usize>)>,
) -> Vec<(String, Vec<usize>)> {
    for entry in catalogue::<Entry>()
        .iter()
        .filter(|e| e.systems.iter().any(|s| s == key) && e.variant.is_none_or(|v| v == variant))
    {
        let title = tr(&entry.title);
        if rows.iter().any(|(label, _)| label == title) {
            continue;
        }
        let ids = of_body(variant, entry.resolve());
        if !ids.is_empty() {
            rows.insert(entry.at.min(rows.len()), (title.to_owned(), ids));
        }
    }
    rows
}

#[derive(serde::Deserialize)]
struct Labels {
    key: String,
    nearby: Text,
    more: Text,
    all: Text,
    notes: Text,
    sources: Text,
    fewer: Text,
}
impl Content for Labels {
    const SECTION: &'static str = "atlas_navigation";
    fn key(&self) -> &str {
        &self.key
    }
}

fn labels() -> Option<&'static Labels> {
    catalogue::<Labels>().get("inside")
}

/// Other curated entries of the same system, closest centres first. Do not list a part twice.
fn nearby(b: &Body, system: usize) -> Vec<(&'static str, &'static [usize])> {
    let group = b.only.as_deref().unwrap_or_default();
    let Some(origin) = bounds_center(group) else {
        return vec![];
    };
    let distance = |ids: &[usize]| {
        bounds_center(ids).map_or(f32::MAX, |p| {
            p.into_iter()
                .zip(origin)
                .map(|(x, y)| (x - y).powi(2))
                .sum()
        })
    };
    let mut list = system_entries(b.variant, system)
        .iter()
        .filter(|(label, ids)| {
            !ids.is_empty()
                && Some(&**label) != b.atlas_title.as_deref()
                && ids.as_slice() != group
                && !ids.iter().all(|i| group.contains(i))
                && !(ATLAS_SYSTEMS[system].key == "integumentary" && group.iter().any(|&i| catalog().parts[i].specimen())
                    && distance(ids) > 0.19 * 0.19)
        })
        .map(|(name, ids)| (name.as_str(), ids.as_slice(), distance(ids)))
        .collect::<Vec<_>>();
    list.sort_by(|a, b| a.2.total_cmp(&b.2));
    list.into_iter().map(|(name, ids, _)| (name, ids)).collect()
}

pub(super) fn sections(s: &AppState, system: usize) -> Vec<El> {
    let Some(labels) = labels() else {
        return vec![];
    };
    let mut rows: Vec<_> = nearby(&s.body, system)
        .into_iter()
        .map(|(name, ids)| {
            let link = rail_link(name, false, move |s| {
                s.ui.atlas_tray = false;
                crate::body::atlas_open_group(s, ids.to_vec(), name.into(), ids.first().copied());
                s.body.atlas_parent = Some(system);
            });
            spotlight_on_hover(link, ids.to_vec(), name.into())
        })
        .collect();
    let mut sections = Vec::new();
    let rest = rows.split_off(rows.len().min(3));
    if !rows.is_empty() {
        sections.push(rail_section(s, 6, tr(&labels.nearby), true, rows));
    }
    if !rest.is_empty() {
        sections.push(rail_section(s, 7, tr(&labels.more), false, rest));
    }
    sections.push(rail_link(tr(&labels.all), false, move |s| {
        crate::body::atlas_open_system(s, system)
    }));
    sections
}

const NOTES: u32 = 1 << 8;
pub(super) fn reading(s: &AppState, id: usize) -> Option<El> {
    let labels = labels()?;
    let notes = notes::sections(&s.body, id);
    let open = s.ui.atlas_sections & NOTES != 0;
    let link = |label: &'static str| {
        el().role("button")
            .label(label)
            .focusable(true)
            .min_h(32.)
            .center_y()
            .child(text(label).font(sans(13., 510.)).color(tint()))
    };
    let mut actions = row().center_y().gap(16.);
    if notes.is_some() {
        actions = actions.child(
            link(tr(if open { &labels.fewer } else { &labels.notes }))
                .expanded(open)
                .on_press(|s: &mut AppState| s.ui.atlas_sections ^= NOTES),
        );
    }
    let subject = &catalog().parts[id];
    let src = match subject.pack() {
        _ if s.body.only.as_deref().and_then(material::eye).is_some() && !s.body.exposed_eye => "Regional specimens",
        37..=60 => "Regional specimens",
        32..=36 => "Additional anatomy meshes",
        _ if subject.detailed() => "Detailed anatomy geometry",
        _ => "Anatomy data attribution",
    };
    actions = actions.child(link(tr(&labels.sources)).on_press(move |s: &mut AppState| {
        s.ui.credits_section = crate::shell::content::credits_section_index(src);
        s.open_sheet(SheetKind::Credits);
    }));
    Some(
        col()
            .w_full()
            .child(actions)
            .children(notes.filter(|_| open)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_extra_row_resolves_without_unknown_parts() {
        let rows = catalogue::<Entry>();
        assert!(rows.errors().is_empty() && rows.len() >= 33);
        for e in rows {
            assert!(!e.resolve().is_empty(), "{}", e.key);
            assert!(
                e.parts.iter().all(|id| part_index(id).is_some()),
                "{}",
                e.key
            );
            if let Some(view) = &e.view { assert!(material::view(view).is_some(), "{view}"); }
            if e.jump.is_some() { assert!(e.destination().is_some(), "{}", e.key); }
            if let Some(key) = &e.next { assert!(named(key).is_some(), "{key}"); }
            for key in &e.systems {
                let i = atlas_system_index(key).unwrap();
                for variant in [0, 1] {
                    if e.variant.is_none_or(|v| v == variant) {
                        assert!(
                            system_entries(variant, i)
                                .iter()
                                .any(|(title, _)| title == tr(&e.title)),
                            "{} {variant}",
                            e.key
                        );
                    }
                }
            }
        }
    }
    #[test]
    fn related_destinations_resolve_on_both_bodies() {
        assert!(labels().is_some() && catalogue::<Labels>().errors().is_empty());
        let mut s = AppState::new();
        for variant in [0, 1] {
            s.body.variant = variant;
            for system in 0..ATLAS_SYSTEMS.len() {
                for (title, ids) in system_entries(variant, system) {
                    s.body.only = Some(ids.clone());
                    s.body.atlas_title = Some(title.clone());
                    for (name, target) in nearby(&s.body, system) {
                        assert_ne!(name, title);
                        assert_ne!(target, ids);
                        assert!(target.iter().all(|&i| i < catalog().parts.len()));
                    }
                }
            }
        }
    }
}
