//! The Add sheet edits an overlay, leaving the underlying preset intact.
use super::*;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
pub(super) struct Added {
    search: TextEdit,
    group: Option<usize>,
    extra: BTreeSet<usize>,
    hidden: BTreeSet<usize>,
    more: usize,
}

impl Added {
    /// What `extend` adds and leaves out.
    pub(super) fn shown(&self) -> (&BTreeSet<usize>, &BTreeSet<usize>) {
        (&self.extra, &self.hidden)
    }
}

pub(super) fn open(s: &mut AppState) {
    let b = &mut s.body;
    if b.compare_mode {
        compare::toggle(b);
    }
    b.adding = true;
    b.listing = false;
    b.resources = false;
    b.tools = false;
    b.add.search = TextEdit::default();
    b.add.group = None;
    b.add.more = 0;
}

pub(super) fn extend(b: &Body, ids: &mut Vec<usize>) {
    let add = &b.add;
    if add.extra.is_empty() && add.hidden.is_empty() {
        return;
    }
    ids.extend(add.extra.iter().copied());
    ids.retain(|i| !add.hidden.contains(i));
    ids.sort_unstable();
    ids.dedup();
}

struct Structure {
    name: String,
    key: String,
    layer: usize,
    ids: Vec<usize>,
}

fn structures() -> &'static [Structure] {
    static INDEX: OnceLock<Vec<Structure>> = OnceLock::new();
    INDEX.get_or_init(|| {
        let parts = &catalog().parts;
        let mut groups = BTreeMap::<String, Vec<usize>>::new();
        for (i, p) in parts.iter().enumerate() {
            if p.pack() == 25 {
                continue;
            }
            groups.entry(label(p).to_lowercase()).or_default().push(i);
        }
        groups
            .into_iter()
            .map(|(key, mut ids)| {
                // Keep both sides, but never stack the FMA and detail surfaces.
                if ids.iter().any(|&i| parts[i].primary()) {
                    ids.retain(|&i| parts[i].primary());
                }
                let p = &parts[ids[0]];
                let mut name = label(p).to_owned();
                if let Some(first) = name.get_mut(..1) {
                    first.make_ascii_uppercase();
                }
                Structure {
                    name,
                    key,
                    layer: p.layer,
                    ids,
                }
            })
            .collect()
    })
}

fn label(p: &Part) -> &str {
    match p.name.split_once(' ') {
        Some(("Left" | "Right" | "left" | "right", rest)) => rest,
        _ => &p.name,
    }
}

fn group_name(layer: usize) -> &'static str {
    match layer {
        2 => "Ligaments",
        _ => LAYERS[layer].1,
    }
}

fn insert(b: &mut Body, item: &Structure) {
    b.add.extra.extend(&item.ids);
    for id in &item.ids {
        b.add.hidden.remove(id);
    }
    b.add.group = None;
    b.add.more = 0;
}

enum Action {
    Hide,
    Show,
    Remove,
}

fn update(b: &mut Body, item: &Structure, action: Action) {
    for id in &item.ids {
        if matches!(action, Action::Remove) {
            b.add.extra.remove(id);
        }
        if matches!(action, Action::Hide) {
            b.add.hidden.insert(*id);
        } else {
            b.add.hidden.remove(id);
        }
    }
    if !matches!(action, Action::Show) {
        b.selected = b.selected.filter(|i| !item.ids.contains(i));
        b.hover = b.hover.filter(|i| !item.ids.contains(i));
    }
}

fn control(label: &str, content: El, action: impl Fn(&mut AppState) + 'static) -> El {
    el().size(30., 32.)
        .center()
        .radius(8.)
        .hover_fill(CARD_HI)
        .role("button")
        .focusable(true)
        .label(label.to_owned())
        .child(content)
        .on_press(action)
}

fn eye(hidden: bool) -> El {
    static EYE: rune::Icon = rune::Icon {
        name: "add-eye",
        view: 24.,
        body: r#"<path fill="none" stroke="currentColor" stroke-width="1.7" d="M2 12Q12 -3 22 12Q12 27 2 12ZM9 12A3 3 0 1 0 15 12A3 3 0 1 0 9 12"/>"#,
    };
    if hidden {
        txt("Show", 9., 600., GOLD)
    } else {
        rune::icon(&EYE, 16.).color(MUTED)
    }
}

fn item_row(b: &Body, item: &'static Structure, present: bool) -> El {
    let hidden = b.add.hidden.contains(&item.ids[0]);
    let mut line = row()
        .w_full()
        .min_h(36.)
        .center_y()
        .radius(8.)
        .hover_fill(CARD)
        .child(
            txt(&item.name, 11.6, 550., if hidden { DIM } else { TEXT })
                .grow(1.)
                .min_w(0.)
                .wrap()
                .role("button")
                .focusable(true)
                .on_press(move |s: &mut AppState| {
                    let b = &mut s.body;
                    b.adding = false;
                    b.selected = Some(item.ids[0]);
                    b.phone = phone::Sheet::Detail;
                    b.focus(&item.ids);
                }),
        );
    if !present {
        return line.child(control(
            &format!("Add to scene · {}", item.key),
            txt("+", 18., 600., GOLD),
            move |s| insert(&mut s.body, item),
        ));
    }
    line = line
        .child(control(
            "Isolate",
            el().size(14., 14.)
                .radius(7.)
                .border(1.5, MUTED)
                .center()
                .child(el().size(6., 6.).radius(3.).fill(MUTED)),
            move |s| {
                s.body.adding = false;
                s.body.inspect(item.ids.clone());
            },
        ))
        .child(control(
            if hidden { "Show" } else { "Hide" },
            eye(hidden),
            move |s| {
                update(
                    &mut s.body,
                    item,
                    if hidden { Action::Show } else { Action::Hide },
                );
            },
        ));
    if b.add.extra.contains(&item.ids[0]) {
        line = line.child(control("Remove", txt("×", 16., 500., MUTED), move |s| {
            update(&mut s.body, item, Action::Remove);
        }));
    }
    line
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn femur_search_prefers_one_primary_pair_per_label() {
        let matches: Vec<_> = structures()
            .iter()
            .filter(|s| s.key.contains("femur"))
            .collect();
        assert_eq!(matches.len(), 2);
        assert_eq!(matches[0].name, "Femur");
        assert_eq!(matches[1].name, "Ligament of head of femur");
        for item in matches {
            assert_eq!(item.ids.len(), 2);
            assert!(item.ids.iter().all(|&id| catalog().parts[id].primary()));
        }
    }

    #[test]
    fn adding_and_hiding_preserve_the_preset() {
        let find = |name| structures().iter().find(|s| s.key == name).unwrap();
        let femur = find("femur");
        let ligament = find("ligament of head of femur");
        let mut b = Body::new();
        b.only = Some(femur.ids.clone());
        b.tree.original = femur.ids.clone();
        b.adding = true;
        b.add.search = TextEdit::new("femur");
        insert(&mut b, ligament);
        insert(&mut b, ligament);
        assert!(b.adding);
        assert_eq!(b.add.search.text, "femur");
        assert_eq!(b.visible().len(), 4);
        update(&mut b, ligament, Action::Hide);
        assert_eq!(b.visible(), femur.ids);
        update(&mut b, ligament, Action::Show);
        assert_eq!(b.visible().len(), 4);
        update(&mut b, ligament, Action::Remove);
        assert_eq!(b.visible(), femur.ids);
        assert_eq!(b.only.as_ref(), Some(&femur.ids));
        assert_eq!(b.tree.original, femur.ids);
        assert!(b.hidden.is_empty());
    }
}

fn dot(layer: usize) -> El {
    el().size(7., 7.)
        .radius(3.5)
        .fill(Color::srgb(LAYERS[layer].2))
}

fn filter(group: Option<usize>, count: usize, active: bool) -> El {
    let label = format!("{}  {count}", group.map_or("All", group_name));
    let mut pill = row()
        .center_y()
        .gap(5.)
        .h(27.)
        .px(10.)
        .radius(14.)
        .fill(if active { TEXT } else { CARD })
        .hover_fill(if active { TEXT } else { CARD_HI });
    if let Some(layer) = group {
        pill = pill.child(dot(layer));
    }
    pill.role("button")
        .focusable(true)
        .label(label.clone())
        .child(txt(label, 10.7, 600., if active { BG } else { PANEL_TEXT }))
        .on_press(move |s: &mut AppState| {
            s.body.add.group = group;
            s.body.add.more = 0;
        })
}

pub(super) fn panel(b: &Body) -> El {
    const PROMPT: &str = "Search or add a structure…";
    let search = row()
        .w_full()
        .center_y()
        .gap(6.)
        .child(
            text_input(&b.add.search, style(11.6, 500.))
                .key("add-search")
                .label(PROMPT)
                .placeholder(PROMPT, MUTED)
                .single_line()
                .grow(1.)
                .min_w(0.)
                .h(37.)
                .padding(10.)
                .radius(10.)
                .fill(CARD)
                .border(1., GOLD.alpha(0.55))
                .color(TEXT)
                .on_edit(|s: &mut AppState| {
                    s.body.add.more = 0;
                    s.body.add.group = None;
                    &mut s.body.add.search
                }),
        )
        .child(control("Close", txt("×", 17., 600., MUTED), |s| {
            s.body.adding = false;
            s.body.phone = phone::Sheet::None;
        }));

    let mut visible = vec![false; catalog().parts.len()];
    for id in b.visible().into_iter().chain(b.add.hidden.iter().copied()) {
        visible[id] = true;
    }
    let query = b.add.search.text.trim().to_lowercase();
    let q = query
        .strip_prefix("left ")
        .or_else(|| query.strip_prefix("right "))
        .unwrap_or(&query);
    let mut counts = [0usize; LAYER_COUNT];
    let mut results = Vec::new();
    for item in structures().iter().filter(|s| s.ids.iter().any(|&i| catalog().parts[i].fits(b.variant))) {
        let present = item.ids.iter().any(|&id| visible[id]);
        // The default skeleton is context, not a list of manual additions.
        if present
            && b.only.is_none()
            && b.system == 0
            && item.layer == 0
            && !b.add.extra.contains(&item.ids[0])
        {
            continue;
        }
        if present {
            counts[item.layer] += 1;
        }
        if (present || !q.is_empty()) && item.key.contains(q) {
            results.push((item, present));
        }
    }
    let group = b.add.group.filter(|&layer| counts[layer] != 0);
    let mut chips = row().w_full().flex_wrap().gap(6.).child(filter(
        None,
        counts.iter().sum(),
        group.is_none(),
    ));
    let mut layers: Vec<_> = (0..LAYER_COUNT).collect();
    layers.sort_by_key(|&i| std::cmp::Reverse(counts[i]));
    for &layer in &layers {
        if counts[layer] > 0 {
            chips = chips.child(filter(Some(layer), counts[layer], group == Some(layer)));
        }
    }
    let mut list = col()
        .w_full()
        .grow(1.)
        .min_h(0.)
        .px(3.)
        .key(format!("add-results-{group:?}-{q}"))
        .scroll(ScrollSpec {
            stick_bottom: false,
        });
    let mut remaining = 60 + b.add.more;
    let mut total = 0;
    for layer in layers {
        if group.is_some_and(|g| g != layer) {
            continue;
        }
        let items = results.iter().filter(|(item, _)| item.layer == layer);
        let n = items.clone().count();
        total += n;
        if n == 0 || remaining == 0 {
            continue;
        }
        list = list.child(
            row()
                .center_y()
                .h(28.)
                .gap(6.)
                .child(dot(layer))
                .child(txt(group_name(layer).to_uppercase(), 9.2, 700., MUTED))
                .child(txt(n.to_string(), 9., 500., MUTED)),
        );
        for &(item, present) in items.take(remaining) {
            list = list.child(item_row(b, item, present));
            remaining -= 1;
        }
    }
    if total == 0 {
        list = list.child(txt(
            if q.is_empty() {
                "Type a name to add a structure."
            } else {
                "No matching structures"
            },
            11.,
            500.,
            MUTED,
        ));
    } else if total > 60 + b.add.more {
        list = list.child(chip("Show more", false, |s| s.body.add.more += 60));
    }
    col()
        .w_full()
        .grow(1.)
        .min_h(0.)
        .child(
            col()
                .w_full()
                .gap(10.)
                .child(search)
                .child(chips)
                .child(rule_line()),
        )
        .child(scrollable("add-list".into(), list))
        .child(rule_line())
        .child(
            col()
                .w_full()
                .gap(3.)
                .child(el().h(4.))
                .child(txt(
                    "Click: card · ◎ isolate · + add · eye hide",
                    9.2,
                    500.,
                    MUTED,
                ))
                .child(
                    txt("Type a name to add a missing structure.", 9.2, 500., MUTED)
                        .w_full()
                        .wrap(),
                ),
        )
}
