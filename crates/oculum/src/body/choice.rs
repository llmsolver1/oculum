//! What the atlas shows, apart from where it is seen from: which parts, in which colours. It is made
//! anew only when something changes that it depends on. A turn changes nothing of it, so it costs
//! nothing then, and the worker gets it once.
use super::{wire::Choice, *};
use std::{
    cell::{Cell, RefCell},
    hash::{DefaultHasher, Hash, Hasher},
    rc::Rc,
};

/// A number that no other choice has had.
pub(super) fn version() -> u32 {
    thread_local! { static LAST: Cell<u32> = const { Cell::new(0) }; }
    LAST.set(LAST.get() + 1);
    LAST.get()
}

/// Everything `make` reads. The catalogue never changes; the material table belongs to the content.
/// In tests every call checks that nothing is missing here.
fn inputs(b: &Body) -> u64 {
    let mut h = DefaultHasher::new();
    oculum_content::registry().version().hash(&mut h);
    // The view: whole body, system or organ, section or not.
    (b.overview, b.variant, b.atlas_system, b.atlas_hidden_layers, b.system, b.mask, b.plane, b.exposed_eye).hash(&mut h);
    (&b.only, &b.hidden, b.previous.is_none(), b.landmarks, b.tree.scene.is_some()).hash(&mut h);
    b.zoom.active.then(|| b.zoom.chain().key).hash(&mut h);
    // What is lit, chosen or compared.
    (b.selected, b.compare_mode, b.compare).hash(&mut h);
    b.spotlight.as_ref().map(|s| &s.0).hash(&mut h);
    b.focused.as_ref().map(|f| &f.ids).hash(&mut h);
    // Opacities, additions and the muscles of a movement.
    (b.bone_opacity.to_bits(), b.opacity.map(f32::to_bits)).hash(&mut h);
    b.add.shown().hash(&mut h);
    b.muscle.motion.map(|_| muscles::prime(b)).hash(&mut h);
    h.finish()
}

/// The choice for the open view: the last one, as long as it is right.
pub(super) fn of(b: &Body) -> Rc<Choice> {
    thread_local! { static LAST: RefCell<Option<(u64, Rc<Choice>)>> = const { RefCell::new(None) }; }
    let key = inputs(b);
    LAST.with_borrow_mut(|last| {
        if let Some((of, choice)) = last && *of == key {
            #[cfg(test)]
            assert!(crate::work::uncounted(|| make(b)).same(choice), "`inputs` lacks something that `make` reads");
            return choice.clone();
        }
        let mut new = make(b);
        // Another way to the same picture is not a new choice.
        let choice = match last.take() {
            Some((_, old)) if old.same(&new) => old,
            _ => {
                new.version = version();
                Rc::new(new)
            }
        };
        *last = Some((key, choice.clone()));
        choice
    })
}

fn make(b: &Body) -> Choice {
    crate::work::add(crate::work::Kind::Choices, 1);
    let preview = b.preview();
    let mut visible = preview.map_or_else(||b.visible(),|(group,_)|group.to_vec());
    if b.compare_mode {
        visible.extend(compare::ids(b));
        visible.sort_unstable();
        visible.dedup();
    }
    // An open organ sits in a faint body and its neighbours, drawn as context.
    let organ = b.overview && !b.compare_mode && (b.plane == 0 || b.zoom.active);
    if organ && !b.exposed_eye && preview.is_none() && b.spotlight.is_none()
        && let Some(view) = b.only.as_deref().and_then(material::eye)
    {
        // The lacrimal gland and ducts belong behind the lids. Keep their
        // original registration for the exposed globe and drainage views.
        visible.retain(|&i| !catalog().parts[i].name.to_ascii_lowercase().contains("lacrimal"));
        visible.extend(view.additions().filter(|&i| b.atlas_hidden_layers & (1 << catalog().parts[i].layer) == 0));
    }
    if b.zoom.active && b.plane!=0 && b.zoom.chain().key=="heart" {
        // The large vessels are separate open-ended parts above the chamber
        // section. At this cut their end caps float over the atrial cavities.
        let roots = material::group("heart:roots");
        let upper = material::group("heart:superior");
        visible.retain(|i| roots.binary_search(i).is_err() && upper.binary_search(i).is_err());
    }
    let lungs = organ && preview.is_none() && (b.respiratory() || b.paired_lungs());
    if lungs {
        // The segment and pleural surfaces duplicate the outer lobar envelope.
        // Keep them selectable in isolation; a stack of them hides the airway tree.
        visible.retain(|&i| {
            let p=&catalog().parts[i];
            p.layer!=7 || (!p.name.contains(" segment of ") && !p.name.eq_ignore_ascii_case("pleura"))
                || b.spotlight.as_ref().is_some_and(|(ids, _)| ids.contains(&i))
        });
        visible.extend(b.lung_context().filter(|&i| {
            !b.hidden.contains(&i) && b.atlas_hidden_layers & (1 << catalog().parts[i].layer) == 0
        }));
        visible.sort_unstable();
        visible.dedup();
    }
    let surround = if organ && (b.system_shell() || lungs) && preview.is_none() {
        catalog().parts.iter().enumerate()
            .filter_map(|(i,p)| (p.primary() && p.fits(b.variant) && p.layer == 14 && b.atlas_hidden_layers & (1<<14)==0 && !b.hidden.contains(&i)).then_some(i))
            .collect()
    } else if organ && b.plane == 0 && preview.is_none() {
        let mut context = b.only.as_deref().map(|g| organ_context(g, b.variant)).unwrap_or_default();
        context.retain(|&i| !b.hidden.contains(&i) && b.atlas_hidden_layers & (1 << catalog().parts[i].layer) == 0);
        context
    } else { Vec::new() };
    if !surround.is_empty() {
        visible.extend(surround.iter().copied());
        visible.sort_unstable();
        visible.dedup();
    }
    material::resolve_overlaps(&mut visible, |i| {
        b.spotlight.as_ref().map(|(ids, _)| ids.as_slice()).or(b.only.as_deref())
            .is_some_and(|group| group.contains(&i)) || b.selected == Some(i)
    });
    let context = b.system == 0
        && b.tree.scene.is_some()
        && b.plane == 0
        && b.mask() & 1 != 0
        && !b.landmarks;
    let mask = mesh_mask(&visible,lungs);
    let walking = organ && preview.is_none() && b.specimen_view().is_some_and(|v| v.walk);
    // GPU upload appends the material ids. Keep colour and opacity together for previews too.
    let stride = catalog().parts.len() + 1;
    let mut colors = vec![0; stride * 2];
    let mut dimmed = Vec::new();
    let shell = b.overview && b.only.is_none() && preview.is_none();
    let paint = |p: &Part| part_color(p, shell);
    if context {
        crate::work::add(crate::work::Kind::Parts, catalog().parts.len());
        for (i, p) in catalog().parts.iter().enumerate() {
            if p.layer == 0 && p.detailed() && !b.hidden.contains(&i) {
                colors[i + 1] = 0x8000_0000 | paint(p);
            }
        }
    }
    let prime = b.muscle.motion.is_some().then(|| muscles::prime(b)).unwrap_or_default();
    crate::work::add(crate::work::Kind::Parts, visible.len());
    let layers = visible.iter().fold(0, |m, &i| m | 1 << catalog().parts[i].layer);
    for i in visible {
        let p = &catalog().parts[i];
        colors[stride + i + 1] = if lungs && material::group("lung:lobes").binary_search(&i).is_ok() {
            b.opacity[p.layer]*0.75
        } else if p.layer == 0 {
            b.bone_opacity
        } else {
            b.opacity[p.layer]
        }
        .to_bits();
        let segment = if b.muscle.motion.is_some() || walking {
            muscles::segment(p)
        } else {
            0
        };
        let ghost = if (shell && p.layer == 14) || surround.binary_search(&i).is_ok() {
            0x8000_0000
        } else if b.compare_mode && b.compare != Some(i) && b.selected != Some(i) {
            0x8000_0000
        } else {
            0
        };
        let outside = b.overview
            && !b.compare_mode
            && ghost == 0
            && b.spotlight.as_ref().map(|(g,_)|g).or_else(||b.focused.as_ref().map(|f|&f.ids))
                .is_some_and(|g|g.binary_search(&i).is_err());
        // Inside an organ the rest of it turns to context, so hidden parts (valves inside the
        // heart) show through; on the whole body and in a system it only darkens.
        let ghost = if outside && b.only.is_some() && b.plane==0 { 0x8000_0000 } else { ghost };
        let dim = outside && ghost == 0;
        if dim {dimmed.push(i+1);}
        colors[i + 1] = ghost
            | (segment << 24)
            | if dim {
                // Outside the spotlight: the same hue, much darker and greyer.
                let c = paint(p);
                let (r, g, bl) = ((c >> 16) & 255, (c >> 8) & 255, c & 255);
                let grey = (r + g + bl) / 3;
                let f = |v: u32| ((v + grey) / 2) * 34 / 100;
                ((f(r) << 16) | (f(g) << 8) | f(bl)).max(0x010101)
            } else if b.compare_mode && b.compare == Some(i) {
                0xf6c868
            } else if b.compare_mode && b.selected == Some(i) {
                0x71d6ff
            } else if prime.binary_search(&i).is_ok() {
                muscles::PRIME
            } else if p.layer == 14 && p.primary() && !surround.is_empty() {
                // Marks the body shell for the context shading.
                0x5b7c95
            } else if organ && p.layer == 5 && is_valve_tissue(&p.name) {
                // Leaflets, cusps and tendon cords: pale, glossy fibrous tissue.
                0xe9d3c4
            } else if organ && b.only.is_some() && (p.layer == 3 || p.layer == 4) && material::group("heart:roots").binary_search(&i).is_ok() {
                // On the opened heart the great-vessel roots read as vessel wall, not as the coronary
                // branches beside them. In a system they have the colour of their blood, as their
                // branches do.
                if p.blood() == 3 { 0xb4554c } else { 0x6d3a52 }
            } else {
                paint(p)
            };
    }
    let mood = match preview.map(|(group,_)|group).or(b.only.as_deref()) {
        Some(group) if organ => organ_mood(group),
        _ => [0.0; 4],
    };
    Choice { version: 0, walk: walking, mask, layers, mood, dimmed, colors }
}

#[cfg(test)]
#[path = "choice_tests.rs"]
mod tests;
