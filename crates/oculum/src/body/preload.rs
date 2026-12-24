//! Which files the reader is likely to need next, from the same entries and destinations as the
//! rails. They stay packed in the browser's store until a view opens them.
use crate::downloads::Need;
use super::{Body, atlas, catalog, material, mesh_mask, organ_context, with_heart_vessels, zoom};
use oculum_mesh::{MODELS, RESPIRATORY_CONTEXT};

pub(super) struct Plan {
    pub chains: Vec<usize>,
    pub files: Vec<(Need, &'static str)>,
    need: Need,
}

impl Plan {
    fn file(&mut self, path: &'static str) {
        if !path.is_empty() && !self.files.iter().any(|(_, p)| *p == path) {
            self.files.push((self.need, path));
        }
    }

    fn meshes(&mut self, mask: u64) {
        if mask & (1 << RESPIRATORY_CONTEXT) != 0 {
            self.file("anatomy/respiratory-context.mesh");
        }
        // The middle models show a group from afar; its full ones, many times larger, come after them.
        let mut later = 0;
        for (full, _, file) in oculum_mesh::MIDDLE {
            if mask & (1 << full) != 0 {
                self.file(file);
                if self.need < Need::System {
                    later |= 1 << full;
                }
            }
        }
        self.models(mask & !later);
        let need = self.need;
        self.need = need.max(Need::System);
        self.models(later);
        self.need = need;
    }

    fn models(&mut self, mask: u64) {
        let mut files: Vec<_> = MODELS.iter().filter(|m| mask & (1 << m.slot) != 0).flat_map(|m| m.files()).collect();
        files.sort_by_key(|f| f.priority);
        for f in files {
            if let Some(surface) = &f.surface {
                self.file(surface.path);
            }
            self.file(f.mesh.path);
        }
    }

    fn chain(&mut self, index: usize) {
        if self.chains.contains(&index) { return; }
        let c = &zoom::chains()[index];
        self.chains.push(index);
        self.file(c.wgsl);
        if let Some(files) = &c.mesh {
            self.file(&files.script);
            // Several megabytes: on a metered connection only when the guide is opened.
            let need = self.need;
            self.need = need.max(Need::System);
            self.file(&files.scene);
            self.need = need;
        }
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
        let mut plan = Plan { chains: vec![], files: vec![], need: Need::Next };
        if b.zoom.active { plan.chain(b.zoom.chain); }
        if let Some(f) = &b.focused {
            if let Some(&id) = f.ids.first() { plan.card(f.station.title(), id, f.ids.len()); }
        } else if let Some(id) = b.selected {
            plan.card(b.atlas_title.as_deref().unwrap_or(""), id, b.only.as_ref().map_or(1, Vec::len));
        }
        // The simplified models of every system: with them, any system opens with a picture.
        plan.file("anatomy/survey-systems.mesh");
        let open = b.atlas_system.or(b.atlas_parent);
        if let Some(system) = open { plan.system(b.variant, system); }
        plan
    }

    /// The models of another system.
    fn other(variant: u8, system: usize) -> Self {
        let mut plan = Plan { chains: vec![], files: vec![], need: Need::Rest };
        for (_, ids) in atlas::system_entries(variant, system) {
            plan.meshes(mesh_mask(ids, false));
        }
        plan
    }

    fn system(&mut self, variant: u8, system: usize) {
        let plan = self;
        let mut neighbours = 0;
        // The entire subsystem outranks the general offline archive. Put
        // secondary, translucent neighbours after all of the actual subjects.
        for (title, ids) in atlas::system_entries(variant, system) {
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
                neighbours |= mesh_mask(&organ_context(&group, variant), false);
            }
        }
        plan.need = Need::System;
        plan.meshes(neighbours);
    }
}

#[cfg(target_arch = "wasm32")]
mod runtime {
    use super::*;
    use std::cell::Cell;

    #[derive(Clone, Copy, PartialEq)]
    struct Selection {
        variant: u8,
        system: Option<usize>,
        subject: Option<usize>,
        station: Option<&'static str>,
        chain: Option<usize>,
    }
    thread_local! {
        /// What is open, and the scene most likely to be opened next.
        static CURRENT: Cell<Option<(Selection, Option<usize>)>> = const { Cell::new(None) };
    }

    pub(in crate::body) fn update(b: &Body) {
        if super::super::link::any_picture() || crate::web::no_gpu() {
            super::super::thumbs::ahead(b.variant);
        }
        let selection = Selection {
            variant: b.variant,
            system: b.atlas_system.or(b.atlas_parent),
            subject: b.selected,
            station: b.focused.as_ref().map(|f| f.station.key.as_str()),
            chain: b.zoom.active.then_some(b.zoom.chain),
        };
        let first = CURRENT.get().filter(|(s, _)| *s == selection).map(|(_, first)| first);
        if let Some(first) = first {
            // The likeliest scene compiles while the reader looks at the organ.
            if !b.zoom.active && b.selected.is_some() && b.flight.is_none() && let Some(chain) = first {
                zoom::warm(chain);
            }
            return;
        }
        if b.zoom.active && !crate::web::metered() {
            zoom::photo::warm(b.zoom.chain());
        }
        let plan = Plan::plan(b);
        CURRENT.set(Some((selection, plan.chains.first().copied())));
        crate::downloads::plan(plan.files);
        // The other systems follow one by one, so that no single step takes long.
        let others = (0..super::super::ATLAS_SYSTEMS.len()).filter(move |i| Some(*i) != selection.system);
        wasm_bindgen_futures::spawn_local(async move {
            for system in others {
                crate::web::sleep(300).await;
                if CURRENT.get().is_none_or(|(s, _)| s != selection) { return; }
                crate::downloads::add(Plan::other(selection.variant, system).files);
            }
        });
    }
}

#[cfg(target_arch = "wasm32")]
pub(super) use runtime::update;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{body::*, state::AppState};

    #[test]
    fn preload_follows_the_selected_system_and_includes_forward_destinations() {
        let mut s = AppState::new();
        let has = |plan: &Plan, need: Need, file: &str| plan.files.iter().any(|(n, p)| *n == need && *p == file);
        let home = Plan::plan(&s.body);
        assert_eq!(home.files.iter().filter(|(n, _)| *n == Need::Next).count(), 1, "from home only the simplified systems are one click away");
        assert!(home.files.iter().all(|(n, _)| *n != Need::System));
        // Scenes are large. The first view asks for none, a view that links to one asks for all of it.
        assert!(home.files.iter().all(|(_, f)| !f.ends_with(".osc.gz")));
        let knee = zoom::chain_index("knee-surgery").expect("the knee guide");
        let mut next = Plan { chains: vec![], files: vec![], need: Need::Next };
        next.chain(knee);
        assert!(has(&next, Need::Next, "packs/zoom-knee-surgery/guide.json"));
        assert!(has(&next, Need::System, "packs/zoom-knee-surgery/knee.osc.gz"));
        assert!(next.files.iter().all(|(n, f)| *n != Need::Next || !f.ends_with(".osc.gz")), "not on a metered connection");
        assert!((0..ATLAS_SYSTEMS.len()).all(|i| {
            let other = Plan::other(0, i);
            !other.files.is_empty() && other.files.iter().all(|(n, _)| *n == Need::Rest)
        }));
        for variant in [0, 1] {
            atlas_set_variant(&mut s, variant);
            for i in 0..ATLAS_SYSTEMS.len() {
                atlas_open_system(&mut s, i);
                let plan = Plan::plan(&s.body);
                let unique = plan.files.iter().map(|(_, p)| p).collect::<std::collections::BTreeSet<_>>();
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
                            let need = if oculum_mesh::middle(m.slot).is_some() { Need::System } else { Need::Next };
                            assert!(has(&plan, need, m.file), "{title} → {}", m.file);
                        }
                    }
                }
            }
        }
        atlas_open_system(&mut s, atlas_system_index("cardiovascular").unwrap());
        let cardiac = Plan::plan(&s.body);
        assert_eq!(zoom::chains()[cardiac.chains[0]].key, "heart");
        for layer in ["cardiac", "arterial", "venous"] {
            let own = |f: &str| f.contains(&format!("/{layer}")) && f.ends_with(".surface");
            assert!(cardiac.files.iter().any(|(_, f)| own(f)), "{layer}");
        }
        atlas_open_system(&mut s, atlas_system_index("respiratory").unwrap());
        let lungs = Plan::plan(&s.body);
        assert!(has(&lungs, Need::Next, "anatomy/respiratory-context.mesh"));
        assert!(lungs.chains.contains(&zoom::chain_index("alveolus").unwrap()));
        assert_eq!(zoom::chains()[lungs.chains[0]].key, "lung");
    }
}
