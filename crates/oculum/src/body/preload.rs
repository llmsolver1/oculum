//! Priorities are derived from the same entries and destinations as the rails.
//! Downloaded models stay compressed in Cache Storage until the studio needs them.
use super::{Body, atlas, catalog, material, mesh_mask, organ_context, with_heart_vessels, zoom};
use oculum_mesh::{MODELS, RESPIRATORY_CONTEXT};

#[derive(Default)]
pub(super) struct Plan {
    pub chains: Vec<usize>,
    pub files: Vec<&'static str>,
}

impl Plan {
    fn file(&mut self, path: &'static str) {
        if !self.files.contains(&path) {
            self.files.push(path);
        }
    }

    fn meshes(&mut self, mask: u64) {
        if mask & (1 << RESPIRATORY_CONTEXT) != 0 {
            self.file("anatomy/respiratory-context.mesh");
        }
        for model in MODELS.iter().filter(|m| mask & (1 << m.slot) != 0) {
            if let Some(path) = model.surface {
                self.file(path);
            }
            self.file(model.file);
        }
    }

    fn chain(&mut self, index: usize) {
        if self.chains.contains(&index) { return; }
        let c = &zoom::chains()[index];
        self.chains.push(index);
        self.meshes(mesh_mask(&c.cut_parts, false));
        for path in c.levels.iter().filter_map(|l| l.photograph.as_deref()) {
            self.file(path);
        }
        if c.key == "lung" && let Some(branch) = zoom::chain_index("alveolus") {
            self.chain(branch);
        }
        for key in c.branches {
            if let Some(i) = zoom::chain_index(key) { self.chain(i); }
        }
    }

    fn card(&mut self, title: &str, id: usize, n: usize) {
        let part = &catalog().parts[id];
        if let Some((atlas::Explore::Ladder(c), _)) =
            atlas::explore_target(title, &part.name, part.layer, n)
        {
            self.chain(c);
        }
    }

    fn plan(b: &Body) -> Self {
        let mut plan = Plan::default();
        if b.zoom.active { plan.chain(b.zoom.chain); }
        if let Some(f) = &b.focused {
            if let Some(&id) = f.ids.first() { plan.card(f.station.title(), id, f.ids.len()); }
        } else if let Some(id) = b.selected {
            plan.card(b.atlas_title.as_deref().unwrap_or(""), id, b.only.as_ref().map_or(1, Vec::len));
        }
        let Some(system) = b.atlas_system.or(b.atlas_parent) else { return plan; };
        let mut neighbours = 0;
        // The entire subsystem outranks the general offline archive. Put
        // secondary, translucent neighbours after all of the actual subjects.
        for (title, ids) in atlas::system_entries(b.variant, system) {
            let Some(&id) = ids.first() else { continue; };
            if let Some((c, _)) = atlas::related::study(ids).filter(|e| e.title() == title).and_then(|e| e.destination()) {
                plan.chain(c);
                continue;
            }
            plan.card(title, id, ids.len());
            if let Some(view) = material::eye(ids) {
                plan.meshes(mesh_mask(&view.additions().collect::<Vec<_>>(), false));
            }
            let group = with_heart_vessels(ids.clone());
            plan.meshes(mesh_mask(&group, false));
            let lobes = material::group("lung:lobes");
            if !lobes.is_empty() && lobes.iter().all(|i| group.contains(i)) {
                plan.meshes(1 << RESPIRATORY_CONTEXT);
            } else {
                neighbours |= mesh_mask(&organ_context(&group), false);
            }
        }
        plan.meshes(neighbours);
        plan
    }
}

#[cfg(target_arch = "wasm32")]
mod runtime {
    use super::*;
    use std::cell::RefCell;

    #[derive(PartialEq)]
    struct Selection {
        variant: u8,
        system: Option<usize>,
        subject: Option<usize>,
        station: Option<&'static str>,
        chain: Option<usize>,
    }
    thread_local! {
        static CURRENT: RefCell<Option<(Selection, Plan)>> = const { RefCell::new(None) };
        static HINTED: RefCell<std::collections::BTreeSet<&'static str>> = const { RefCell::new(std::collections::BTreeSet::new()) };
    }

    pub(in crate::body) fn update(b: &Body) {
        let selection = Selection {
            variant: b.variant,
            system: b.atlas_system.or(b.atlas_parent),
            subject: b.selected,
            station: b.focused.as_ref().map(|f| f.station.key.as_str()),
            chain: b.zoom.active.then_some(b.zoom.chain),
        };
        CURRENT.with_borrow_mut(|current| {
            if let Some((_, plan)) = current.as_ref().filter(|(key, _)| *key == selection) {
                // The likeliest scene compiles while the reader looks at the organ.
                if !b.zoom.active && b.selected.is_some() && b.flight.is_none()
                    && let Some(&chain) = plan.chains.first()
                {
                    zoom::warm(chain);
                }
                return;
            }
            let plan = Plan::plan(b);
            zoom::preload(&plan.chains);
            if b.zoom.active && !crate::web::save_data() {
                zoom::photo::warm(b.zoom.chain());
            }
            if !crate::web::service_worker_active() && !crate::web::save_data() {
                for &path in &plan.files {
                    if HINTED.with_borrow_mut(|seen| seen.insert(path)) {
                        let _ = crate::web::prefetch(path);
                    }
                }
            }
            *current = Some((selection, plan));
        });
    }

    pub(in crate::body) fn next(paths: &[&str]) -> usize {
        CURRENT.with_borrow(|current| current.as_ref().and_then(|(_, plan)| {
            plan.files.iter().find_map(|file| paths.iter().position(|p| p == file))
        }).unwrap_or(0))
    }
}

#[cfg(target_arch = "wasm32")]
pub(super) use runtime::{next, update};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{body::*, state::AppState};

    #[test]
    fn preload_follows_the_selected_system_and_includes_forward_destinations() {
        let mut s = AppState::new();
        assert!(Plan::plan(&s.body).files.is_empty());
        for variant in [0, 1] {
            atlas_set_variant(&mut s, variant);
            for i in 0..ATLAS_SYSTEMS.len() {
                atlas_open_system(&mut s, i);
                let plan = Plan::plan(&s.body);
                let unique = plan.files.iter().collect::<std::collections::BTreeSet<_>>();
                assert_eq!(unique.len(), plan.files.len());
                for (title, ids) in atlas::system_entries(variant, i) {
                    if let Some((c, _)) = atlas::related::study(ids).and_then(|e| e.destination()) {
                        assert!(plan.chains.contains(&c));
                        continue;
                    }
                    let p = &catalog().parts[ids[0]];
                    if let Some((atlas::Explore::Ladder(c), _)) =
                        atlas::explore_target(title, &p.name, p.layer, ids.len()) {
                        assert!(plan.chains.contains(&c), "{title}");
                    }
                    for m in MODELS {
                        if mesh_mask(ids, false) & (1 << m.slot) != 0 {
                            assert!(plan.files.contains(&m.file), "{title} → {}", m.file);
                        }
                    }
                }
            }
        }
        atlas_open_system(&mut s, atlas_system_index("cardiovascular").unwrap());
        let cardiac = Plan::plan(&s.body);
        assert_eq!(zoom::chains()[cardiac.chains[0]].key, "heart");
        for layer in ["cardiac", "arterial", "venous"] {
            assert!(cardiac.files.iter().any(|f| f.ends_with(&format!("/{layer}.surface"))));
        }
        atlas_open_system(&mut s, atlas_system_index("respiratory").unwrap());
        let lungs = Plan::plan(&s.body);
        assert!(lungs.files.contains(&"anatomy/respiratory-context.mesh"));
        assert!(lungs.chains.contains(&zoom::chain_index("alveolus").unwrap()));
        assert_eq!(zoom::chains()[lungs.chains[0]].key, "lung");
    }
}
