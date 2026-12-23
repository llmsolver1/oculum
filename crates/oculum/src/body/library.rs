//! Catalog browser. Keep navigation independent of the scene until a 3D link is used.
use super::*;
use std::collections::HashMap;

#[derive(Default)]
pub(super) struct Library {
    pub active: bool,
    query: TextEdit,
    initial: Option<char>,
    page: usize,
    history: Vec<(Entry, usize)>,
}

pub(super) fn open(s: &mut AppState) {
    s.body.phone = phone::Sheet::None;
    s.body.resources = false;
    s.body.library.active = true;
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Entry {
    Concept(usize),
    Model(usize),
}

impl Entry {
    /// Whether the male (0) or female (1) body has any of it.
    fn fits(self, variant: u8) -> bool {
        let parts = &catalog().parts;
        match self {
            Self::Concept(i) => catalog().concepts[i].elements.iter().any(|&p| parts[p].fits(variant)),
            Self::Model(i) => parts[i].fits(variant),
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Concept(i) => &catalog().concepts[i].name,
            Self::Model(i) => &catalog().parts[i].name,
        }
    }

    fn caption(self) -> String {
        match self {
            Self::Concept(i) => {
                let c = &catalog().concepts[i];
                let n = c.elements.len();
                format!("{} · {n} model{}", c.id, if n == 1 { "" } else { "s" })
            }
            Self::Model(i) => {
                let p = &catalog().parts[i];
                let layer = if p.pack() == 25 {
                    "Orbit"
                } else if p.attachment() {
                    "Attachment"
                } else {
                    LAYERS[p.layer].1
                };
                format!("{layer} · {} · {}", p.concept_id, p.id)
            }
        }
    }
}

#[derive(Default)]
struct Links {
    broader: Vec<Entry>,
    narrower: Vec<Entry>,
}

struct Index {
    names: HashMap<String, Vec<Entry>>,
    // Row numbers are in alphabetical order, including in the substring index.
    rows: Vec<(String, String, Entry)>,
    trigrams: HashMap<[u8; 3], Vec<usize>>,
    memberships: Vec<Vec<Entry>>,
    links: Vec<Links>,
}

fn index() -> &'static Index {
    static INDEX: OnceLock<Index> = OnceLock::new();
    INDEX.get_or_init(|| {
        let data = catalog();
        let mut names = HashMap::<String, Vec<Entry>>::new();
        let mut rows = Vec::new();
        let mut add = |entry: Entry, ids: String| {
            let name = entry.name().to_lowercase();
            names.entry(name.clone()).or_default().push(entry);
            rows.push((name, ids.to_lowercase(), entry));
        };
        let mut memberships = vec![vec![]; data.parts.len()];
        for (i, c) in data.concepts.iter().enumerate() {
            add(Entry::Concept(i), c.id.clone());
            for &part in &c.elements {
                memberships[part].push(Entry::Concept(i));
            }
        }
        for (i, p) in data.parts.iter().enumerate() {
            add(Entry::Model(i), format!("{} {}", p.id, p.concept_id));
        }
        rows.sort_by(|a, b| a.0.cmp(&b.0));
        let mut trigrams = HashMap::<[u8; 3], Vec<usize>>::new();
        for (i, (name, ids, _)) in rows.iter().enumerate() {
            for text in [name, ids] {
                for gram in text.as_bytes().windows(3) {
                    let hits = trigrams.entry([gram[0], gram[1], gram[2]]).or_default();
                    if hits.last() != Some(&i) {
                        hits.push(i);
                    }
                }
            }
        }

        // The FMA export has sorted mesh sets, not ontology edges. Show nearest
        // strict supersets only; equal coverage does not imply a parent relation.
        let elements = |entry: Entry| match entry {
            Entry::Concept(i) => &data.concepts[i].elements,
            Entry::Model(_) => unreachable!(),
        };
        for groups in &mut memberships {
            groups.sort_by_key(|&e| elements(e).len());
        }
        let mut links: Vec<Links> = (0..data.concepts.len()).map(|_| Links::default()).collect();
        for (i, c) in data.concepts.iter().enumerate() {
            let Some(&seed) = c.elements.iter().min_by_key(|&&p| memberships[p].len()) else {
                continue;
            };
            for &parent in &memberships[seed] {
                let set = elements(parent);
                let covers = |ids: &[usize]| ids.iter().all(|id| set.binary_search(id).is_ok());
                if set.len() <= c.elements.len()
                    || !covers(&c.elements)
                    || links[i]
                        .broader
                        .iter()
                        .any(|&e| elements(e).len() < set.len() && covers(elements(e)))
                {
                    continue;
                }
                links[i].broader.push(parent);
                if let Entry::Concept(j) = parent {
                    links[j].narrower.push(Entry::Concept(i));
                }
            }
        }
        for group in &mut links {
            group.narrower.sort_by_key(|e| e.name());
        }
        Index {
            names,
            rows,
            trigrams,
            memberships,
            links,
        }
    })
}

impl Index {
    fn search(&self, q: &str, initial: Option<char>) -> Vec<Entry> {
        if let Some(ch) = initial {
            let prefix = ch.to_ascii_lowercase().to_string();
            let start = self.rows.partition_point(|row| row.0 < prefix);
            return self.rows[start..]
                .iter()
                .take_while(|row| row.0.starts_with(&prefix))
                .map(|row| row.2)
                .collect();
        }
        let terms: Vec<_> = q.split_whitespace().collect();
        // Verify all terms only against the shortest posting list. One- and
        // two-character searches fall back to the normalized alphabetical rows.
        let candidates = terms
            .iter()
            .flat_map(|t| t.as_bytes().windows(3))
            .map(|gram| {
                self.trigrams
                    .get(gram)
                    .map(Vec::as_slice)
                    .unwrap_or_default()
            })
            .min_by_key(|ids| ids.len());
        let mut results = Vec::new();
        let mut check = |i: usize| {
            let (name, ids, entry) = &self.rows[i];
            if terms.iter().all(|&t| name.contains(t) || ids.contains(t)) {
                let rank = if name == q || ids.split_whitespace().next() == Some(q) {
                    (0, 0)
                } else {
                    (if name.starts_with(q) { 1 } else { 2 }, name.len())
                };
                results.push((rank, *entry));
            }
        };
        match candidates {
            Some(ids) => ids.iter().copied().for_each(&mut check),
            None => (0..self.rows.len()).for_each(&mut check),
        }
        results.sort_by_key(|x| x.0);
        results.into_iter().map(|x| x.1).collect()
    }
}

fn scene(s: &mut AppState, system: usize) {
    s.body.library.active = false;
    show_body(s);
    let b = &mut s.body;
    b.load_system(system);
    b.plane = 0;
    b.layers = false;
    b.tools = false;
    b.scenes = false;
}

fn system_for(layer: usize) -> Option<usize> {
    SYSTEMS
        .iter()
        .position(|&(_, mask, _)| mask & (1 << layer) != 0)
}

fn show(s: &mut AppState, entry: Entry) {
    let ids = match entry {
        Entry::Concept(i) => catalog().concepts[i].elements.clone(),
        Entry::Model(i) => vec![i],
    };
    let p = &catalog().parts[ids[0]];
    if p.pack() == 25 {
        scene(s, 0);
        s.body.orbit = true;
        s.body.subsection = if p.id.starts_with("MR-female") { 5 } else { 4 };
    } else {
        scene(s, system_for(p.layer).unwrap_or(0));
    }
    s.body.isolate(ids);
}

fn link(entry: Entry, selected: bool) -> El {
    row()
        .w_full()
        .center_y()
        .gap(8.)
        .padding(10.)
        .radius(10.)
        .fill(if selected { GOLD_BG } else { CARD })
        .hover_fill(CARD_HI)
        .role("button")
        .focusable(true)
        .label(entry.name())
        .child(
            col()
                .grow(1.)
                .min_w(0.)
                .gap(3.)
                .child(txt(entry.name(), 12., 600., TEXT).w_full().wrap())
                .child(note(entry.caption(), MUTED)),
        )
        .child(txt("›", 16., 500., GOLD))
        .on_press(move |s: &mut AppState| {
            let history = &mut s.body.library.history;
            if history.last().map(|x| x.0) != Some(entry) {
                history.push((entry, 0));
            }
        })
}

const PAGE: usize = 24;

fn pages(entries: &[Entry], page: usize, detail: bool, selected: Option<Entry>) -> El {
    let total = entries.len().div_ceil(PAGE).max(1);
    let page = page.min(total - 1);
    let go = move |next: usize| {
        move |s: &mut AppState| {
            let lib = &mut s.body.library;
            if detail {
                if let Some(item) = lib.history.last_mut() {
                    item.1 = next;
                }
            } else {
                lib.page = next;
                lib.history.clear();
            }
        }
    };
    let mut list = col().w_full().gap(5.);
    if total > 1 {
        list = list.child(
            row()
                .w_full()
                .center_y()
                .justify_between()
                .child(chip("‹ Prev", false, go(page.saturating_sub(1))))
                .child(txt(format!("{} / {total}", page + 1), 11., 550., MUTED))
                .child(chip("Next ›", false, go((page + 1).min(total - 1)))),
        );
    }
    for &entry in entries.iter().skip(page * PAGE).take(PAGE) {
        list = list.child(link(entry, selected == Some(entry)));
    }
    list
}

fn pane(key: String) -> El {
    col()
        .key(key)
        .grow(1.)
        .min_h(0.)
        .min_w(0.)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .padding(12.)
        .gap(10.)
        .fill(PANEL)
        .radius(14.)
}

fn browse(lib: &Library, wide: bool, variant: u8) -> El {
    let q = lib.query.text.trim().to_lowercase();
    let idx = index();
    let mut content = pane(format!("library-list-{q}-{:?}-{}", lib.initial, lib.page));
    if q.is_empty() {
        let mut letters = row().w_full().flex_wrap().gap(4.);
        for ch in 'A'..='Z' {
            let active = lib.initial == Some(ch);
            letters = letters.child(
                chip(ch.to_string(), active, move |s| {
                    let lib = &mut s.body.library;
                    lib.initial = (!active).then_some(ch);
                    lib.page = 0;
                    lib.history.clear();
                })
                .w(32.)
                .px(0.),
            );
        }
        content = content.child(eyebrow("A–Z INDEX")).child(letters);
        if lib.initial.is_none() {
            if !wide {
                let mut systems = row().w_full().flex_wrap().gap(5.);
                for (i, &(title, _, _)) in SYSTEMS.iter().enumerate() {
                    systems = systems.child(chip(title, false, move |s| scene(s, i)));
                }
                content = content.child(eyebrow("OPEN A SYSTEM IN 3D")).child(systems);
            }
            content = content.child(eyebrow("BROWSE CONCEPTS"));
            for name in [
                "heart",
                "brain",
                "skull",
                "spinal cord",
                "liver",
                "kidney",
                "femur",
            ] {
                if let Some(&entry) = idx.names.get(name).and_then(|v| v.first()) {
                    content =
                        content.child(link(entry, lib.history.last().map(|x| x.0) == Some(entry)));
                }
            }
            return content;
        }
    }
    let mut entries = idx.search(&q, lib.initial);
    entries.retain(|e| e.fits(variant));
    if entries.is_empty() {
        return content
            .child(section_title("No matches"))
            .child(lead("Try a shorter name or clear the search."));
    }
    content
        .child(eyebrow(format!("RESULTS · {}", entries.len())))
        .child(pages(
            &entries,
            lib.page,
            false,
            lib.history.last().map(|x| x.0),
        ))
}

fn systems() -> El {
    let mut content = pane("library-systems".into())
        .child(eyebrow("3D ATLAS"))
        .child(section_title("Open a body system").w_full().wrap());
    for (i, &(title, mask, _)) in SYSTEMS.iter().enumerate() {
        let layers = LAYERS
            .iter()
            .enumerate()
            .filter_map(|(j, layer)| (mask & (1 << j) != 0).then_some(layer.1))
            .collect::<Vec<_>>()
            .join(" · ");
        content = content.child(
            row()
                .w_full()
                .center_y()
                .gap(8.)
                .padding(12.)
                .radius(10.)
                .fill(CARD)
                .hover_fill(CARD_HI)
                .focusable(true)
                .role("button")
                .label(title)
                .child(
                    col()
                        .grow(1.)
                        .min_w(0.)
                        .gap(4.)
                        .child(section_title(title).w_full().wrap())
                        .child(note(layers, MUTED)),
                )
                .child(eyebrow("3D ›"))
                .on_press(move |s: &mut AppState| scene(s, i)),
        );
    }
    content.child(chip("Eye · 3D, sections & cells", false, |s| {
        s.body.library.active = false;
        open_eye(s);
    }))
}

fn details(entry: Entry, page: usize, variant: u8) -> El {
    let idx = index();
    let mut content = pane(format!("library-detail-{entry:?}-{page}"))
        .child(eyebrow(match entry {
            Entry::Concept(_) => "FMA CONCEPT",
            Entry::Model(_) => "3D MODEL",
        }))
        .child(txt(entry.name(), 21., 650., TEXT).w_full().wrap())
        .child(note(entry.caption(), MUTED))
        .child(chip("View in 3D", true, move |s| show(s, entry)).h(42.));
    let name = entry.name().to_lowercase();
    let base = name
        .strip_prefix("origin · ")
        .or_else(|| name.strip_prefix("insertion · "))
        .unwrap_or(&name);
    let opposite = base
        .strip_prefix("left ")
        .map(|n| format!("right {n}"))
        .or_else(|| base.strip_prefix("right ").map(|n| format!("left {n}")));
    let mut related = Vec::new();
    for key in [
        base.to_owned(),
        format!("origin · {base}"),
        format!("insertion · {base}"),
        opposite.unwrap_or_default(),
    ] {
        if let Some(matches) = idx.names.get(&key) {
            related.extend(matches.iter().copied().filter(|&e| e != entry));
        }
    }
    let single;
    let (parents, models) = match entry {
        Entry::Concept(i) => {
            if let Some(text) = study_note(entry.name()) {
                content = content.child(lead(text));
            }
            (
                &idx.links[i].broader,
                catalog().concepts[i].elements.as_slice(),
            )
        }
        Entry::Model(i) => {
            let p = &catalog().parts[i];
            if p.pack() == 25 {
                let female = p.id.starts_with("MR-female");
                content = content.child(chip("Open orbital MRI", false, move |s| {
                    s.body.library.active = false;
                    mri_model(s, female);
                }));
            } else {
                content = content.child(lead(study_note(&p.name).unwrap_or(
                    if p.attachment() {
                        "This footprint marks a muscle attachment on bone."
                    } else {
                        LAYERS[p.layer].3
                    },
                )));
            }
            single = [i];
            (&idx.memberships[i], single.as_slice())
        }
    };
    let mut actions = row().w_full().flex_wrap().gap(6.);
    let mut mask = 0u32;
    for &id in models {
        let p = &catalog().parts[id];
        if p.pack() != 25 {
            mask |= 1 << p.layer;
        }
    }
    for (i, &(title, bits, _)) in SYSTEMS.iter().enumerate() {
        if bits & mask != 0 && (i != 1 || mask & 2 != 0) {
            actions = actions.child(chip(format!("{title} ›"), false, move |s| scene(s, i)));
        }
    }
    if mask != 0 {
        content = content.child(actions);
    }
    if !related.is_empty() {
        content = content.child(eyebrow("RELATED ANATOMY"));
        for e in related {
            content = content.child(link(e, false));
        }
    }
    if !parents.is_empty() {
        content = content.child(eyebrow("CONTAINING GROUPS"));
        for &e in parents.iter().filter(|e| e.fits(variant)) {
            content = content.child(link(e, false));
        }
    }
    if let Entry::Concept(i) = entry {
        let children = &idx.links[i].narrower;
        if !children.is_empty() {
            content = content.child(eyebrow("NARROWER GROUPS"));
            for &e in children.iter().filter(|e| e.fits(variant)) {
                content = content.child(link(e, false));
            }
        }
        let entries = models.iter().copied().map(Entry::Model).filter(|e| e.fits(variant)).collect::<Vec<_>>();
        content = content
            .child(eyebrow(format!("MODELS · {}", entries.len())))
            .child(pages(&entries, page, true, None));
    }
    content
}

pub(super) fn view(s: &AppState, w: f32, h: f32) -> El {
    let lib = &s.body.library;
    let wide = w >= 720.;
    let selected = lib.history.last().copied();
    let mut header = row().w_full().center_y().gap(8.);
    if selected.is_some() {
        header = header.child(chip("‹ Back", false, |s| {
            s.body.library.history.pop();
        }));
    }
    header = header
        .child(txt(
            if w < 400. {
                "Library"
            } else {
                "Anatomy library"
            },
            17.,
            650.,
            TEXT,
        ))
        .child(el().grow(1.))
        .child(chip("Close", false, |s| s.body.library.active = false));
    let search = row()
        .w_full()
        .center_y()
        .gap(6.)
        .child(
            text_input(&lib.query, style(12., 450.))
                .key("library-search")
                .label("Search the anatomy library")
                .placeholder("Search by name or ID", MUTED)
                .single_line()
                .grow(1.)
                .min_w(0.)
                .h(40.)
                .padding(10.)
                .radius(10.)
                .fill(INSET)
                .border(1., BORDER_HI)
                .color(TEXT)
                .on_edit(|s: &mut AppState| {
                    let lib = &mut s.body.library;
                    lib.history.clear();
                    lib.page = 0;
                    lib.initial = None;
                    &mut lib.query
                }),
        )
        .child(chip("Index", false, |s| {
            s.body.library = Library {
                active: true,
                ..Default::default()
            }
        }));
    let mut body = row().grow(1.).min_h(0.).w_full().gap(12.);
    if wide || selected.is_none() {
        body = body.child(scrollable("library-browse".into(), browse(lib, wide, s.body.variant)));
    }
    if let Some((entry, page)) = selected {
        body = body.child(scrollable("library-entry".into(), details(entry, page, s.body.variant)));
    } else if wide {
        body = body.child(scrollable("library-systems-area".into(), systems()));
    }
    col()
        .size(w, h)
        .fill(BG)
        .padding(if wide { 20. } else { 8. })
        .gap(10.)
        .child(header)
        .child(search)
        .child(body)
}
