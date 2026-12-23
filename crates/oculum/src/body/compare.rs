//! Temporary pair overlay. Neither slot changes the underlying scene.
use super::*;
use std::f32::consts::{FRAC_PI_2, PI};

const KEYS: [&str; 2] = ["compare-first", "compare-second"];
const LABELS: [&str; 2] = ["1st structure…", "2nd structure…"];
const VIEWS: [(&str, [f32; 2]); 4] = [
    ("Front", [0., 0.]),
    ("Side", [FRAC_PI_2, 0.]),
    ("Axial", [0., FRAC_PI_2]),
    ("Back", [PI, 0.]),
];

fn ink(slot: usize) -> Color {
    Color::srgb([0xf6c868, 0x71d6ff][slot])
}

#[derive(Default)]
pub(super) struct Pair {
    searches: [TextEdit; 2],
    active: usize,
    collapsed: bool,
    axis: usize,
    before: Option<Before>,
}

struct Before {
    pose: [f32; 8],
    plane: i32,
    cut: f32,
    selected: Option<usize>,
}

fn restore_camera(b: &mut Body, [x, y, z, half, yaw, pitch, px, py]: [f32; 8]) {
    b.fly(0.);
    b.pivot = [x, y, z];
    b.half = half;
    b.angles = [yaw, pitch];
    b.pan = [px, py];
}

pub(super) fn ids(b: &Body) -> Vec<usize> {
    if !b.compare_mode {
        return vec![];
    }
    [b.compare, b.selected].into_iter().flatten().collect()
}

pub(super) fn height(b: &Body) -> f32 {
    if b.pair.collapsed {
        return 62.;
    }
    if b.compare.is_some() && b.selected.is_some() {
        return 780.;
    }
    let base = if b.compare.is_some() || b.selected.is_some() {
        288.
    } else {
        260.
    };
    let slot = b.pair.active;
    if b.pair.searches[slot].text.is_empty() {
        base
    } else {
        base + 41. * matches(b, slot).len().max(1) as f32
    }
}

pub(super) fn toggle(b: &mut Body) {
    b.hover = None;
    b.adding = false;
    b.listing = false;
    b.resources = false;
    b.tools = false;
    if b.compare_mode {
        b.compare_mode = false;
        b.compare = None;
        b.selected = None;
        if let Some(before) = b.pair.before.take() {
            restore_camera(b, before.pose);
            b.plane = before.plane;
            b.cut = before.cut;
            b.selected = before.selected;
        }
        b.pair = Pair::default();
        return;
    }
    b.pair = Pair {
        before: Some(Before {
            pose: b.pose(),
            plane: b.plane,
            cut: b.cut,
            selected: b.selected,
        }),
        ..Default::default()
    };
    b.compare_mode = true;
    b.compare = None;
    b.plane = 0;
    b.cut = 0.;
    if let Some(i) = b.selected.take() {
        choose(b, i);
    }
}

fn focus(b: &mut Body) {
    b.hover = None;
    b.plane = 0;
    b.cut = 0.;
    let group = ids(b);
    if !group.is_empty() {
        b.focus(&group);
    } else if let Some(before) = &b.pair.before {
        restore_camera(b, before.pose);
    }
}

pub(super) fn choose(b: &mut Body, id: usize) {
    let slot = b.pair.active;
    if [b.selected, b.compare][slot] == Some(id) {
        return;
    }
    if slot == 0 {
        b.compare = Some(id);
    } else {
        b.selected = Some(id);
    }
    b.pair.searches[slot] = TextEdit::default();
    b.pair.active = usize::from(b.compare.is_some());
    b.pair.axis = 0;
    focus(b);
}

fn select(b: &mut Body, slot: usize, id: usize, tx: &mut Tx) {
    b.pair.active = slot;
    choose(b, id);
    if b.compare.is_none() || b.selected.is_none() {
        tx.focus_when_shown(KEYS[b.pair.active], true);
    }
}

fn clear(b: &mut Body, slot: usize, tx: &mut Tx) {
    if slot == 0 {
        b.compare = None;
    } else {
        b.selected = None;
    }
    b.pair.active = slot;
    b.pair.searches[slot] = TextEdit::default();
    focus(b);
    tx.focus_when_shown(KEYS[slot], true);
}

// Keep the first chosen side for subsequent searches. Direct scene picks
// remain literal, so a user can also compare contralateral structures.
fn split(name: &str) -> (Option<&'static str>, &str) {
    for side in ["Left", "Right"] {
        if let Some((prefix, rest)) = name.split_once(' ')
            && prefix.eq_ignore_ascii_case(side)
        {
            return (Some(side), rest);
        }
    }
    (None, name)
}

fn title(i: usize) -> String {
    let mut name = split(&catalog().parts[i].name).1.to_owned();
    if let Some(first) = name.get_mut(..1) {
        first.make_ascii_uppercase();
    }
    name
}

fn matches(b: &Body, slot: usize) -> Vec<usize> {
    let query = b.pair.searches[slot].text.trim();
    let (requested, term) = split(query);
    if term.is_empty() {
        return vec![];
    }
    let parts = &catalog().parts;
    let other = [b.selected, b.compare][slot].map(|i| split(&parts[i].name));
    let side = other.and_then(|p| p.0).or(requested).unwrap_or("Right");
    let term = term.to_lowercase();
    static INDEX: OnceLock<Vec<(usize, String)>> = OnceLock::new();
    let entries = INDEX.get_or_init(|| {
        parts
            .iter()
            .enumerate()
            .filter(|(_, p)| p.primary())
            .map(|(i, p)| (i, split(&p.name).1.to_lowercase()))
            .collect()
    });
    let mut found = Vec::new();
    for (i, name) in entries {
        if name.contains(&term) && parts[*i].fits(b.variant) && !other.is_some_and(|p| p.1.eq_ignore_ascii_case(name)) {
            let wrong_side = split(&parts[*i].name).0.is_some_and(|s| s != side);
            found.push((!name.starts_with(&term), name.len(), name, wrong_side, *i));
        }
    }
    found.sort_unstable();
    found.dedup_by_key(|r| r.2);
    found.into_iter().take(12).map(|r| r.4).collect()
}

fn field(b: &Body, slot: usize) -> El {
    let id = [b.compare, b.selected][slot];
    let edit = &b.pair.searches[slot];
    let color = ink(slot);
    let mut line = row()
        .w_full()
        .min_h(46.)
        .px(10.)
        .center_y()
        .gap(7.)
        .radius(11.)
        .fill(CARD)
        .border(
            1.,
            if id.is_some() || b.pair.active == slot {
                color.alpha(0.65)
            } else {
                BORDER_HI
            },
        )
        .child(
            el().size(10., 10.)
                .radius(5.)
                .border(2., color)
                .fill(if id.is_some() { color } else { CARD }),
        );
    if let Some(i) = id {
        let p = &catalog().parts[i];
        return line
            .role("button")
            .label(format!("Replace {}", p.name))
            .focusable(true)
            .hover_fill(CARD_HI)
            .child(txt(title(i), 13., 650., TEXT).min_w(0.).grow(1.).wrap())
            .child(txt(LAYERS[p.layer].1, 10., 500., MUTED).max_w(80.).wrap())
            .child(txt("×", 14., 600., MUTED))
            .on_press(move |s: &mut AppState, tx: &mut Tx| clear(&mut s.body, slot, tx));
    }
    line = line.child(
        text_input(edit, style(13., 550.).lh(18.))
            .key(KEYS[slot])
            .label(LABELS[slot])
            .placeholder(LABELS[slot], MUTED)
            .grow(1.)
            .min_w(0.)
            .h(42.)
            .py(12.)
            .color(TEXT)
            .single_line()
            .on_focus_change(move |s: &mut AppState, focused, _| {
                if focused {
                    s.body.pair.active = slot;
                }
            })
            .on_edit(move |s: &mut AppState| &mut s.body.pair.searches[slot])
            .on_submit(move |s: &mut AppState, tx| {
                if let Some(&i) = matches(&s.body, slot).first() {
                    select(&mut s.body, slot, i, tx);
                }
            }),
    );
    let mut items = col().w_full().radius(10.).fill(INSET);
    if edit.text.is_empty() || b.pair.active != slot {
        return items.child(line);
    }
    line = line.child(
        txt("×", 16., 600., MUTED)
            .padding(5.)
            .role("button")
            .label(format!("Clear {}", LABELS[slot]))
            .focusable(true)
            .on_press(move |s: &mut AppState, tx: &mut Tx| clear(&mut s.body, slot, tx)),
    );
    items = items.child(line);
    let results = matches(b, slot);
    if results.is_empty() {
        items = items.child(lead("No matching structures.").padding(8.));
    }
    for i in results {
        let p = &catalog().parts[i];
        let layer = LAYERS[p.layer];
        items = items.child(
            row()
                .w_full()
                .min_h(40.)
                .center_y()
                .gap(7.)
                .padding(8.)
                .role("button")
                .label(format!("{} · {}", title(i), layer.1))
                .focusable(true)
                .hover_fill(CARD_HI)
                .child(el().size(8., 8.).radius(4.).fill(Color::srgb(layer.2)))
                .child(txt(title(i), 12., 600., TEXT).min_w(0.).grow(1.).wrap())
                .child(txt(layer.1, 10., 500., MUTED).max_w(78.).wrap())
                .on_press(move |s: &mut AppState, tx: &mut Tx| select(&mut s.body, slot, i, tx)),
        );
    }
    items
}

fn view(b: &mut Body, index: usize) {
    focus(b);
    b.angles = VIEWS[index].1;
}

fn views(b: &Body) -> El {
    let mut bar = row().w_full().radius(18.).padding(3.).fill(CARD);
    for (index, (name, angles)) in VIEWS.into_iter().enumerate() {
        bar = bar.child(
            el().grow(1.)
                .h(30.)
                .center()
                .role("button")
                .label(name)
                .focusable(true)
                .radius(15.)
                .hover_fill(CARD_HI)
                .fill(if b.angles == angles && b.plane == 0 {
                    BORDER_HI
                } else {
                    CARD
                })
                .child(txt(name, 11., 600., PANEL_TEXT))
                .on_press(move |s: &mut AppState| view(&mut s.body, index)),
        );
    }
    bar
}

fn interval(p: &Part, axis: usize) -> [f32; 2] {
    p.bounds.map(|point| point[axis])
}

// Distances to the midsagittal plane, including structures crossing it.
fn projection(p: &Part, axis: usize) -> [f32; 2] {
    let [lo, hi] = interval(p, axis);
    if axis != 0 {
        [lo, hi]
    } else {
        [lo.max(-hi).max(0.), lo.abs().max(hi.abs())]
    }
}

fn relation(pair: [&Part; 2], axis: usize) -> El {
    let (heading, high, from, to, angle) = [
        ("MEDIAL · LATERAL", "lateral", "Medial", "Lateral", 0),
        ("SUPERIOR · INFERIOR", "superior", "Bottom", "Top", 0),
        ("ANTERIOR · POSTERIOR", "anterior", "Back", "Front", 1),
    ][axis];
    let ranges = pair.map(|p| projection(p, axis));
    let [[a, b], [c, d]] = ranges;
    let delta = (a + b - c - d) * 0.5;
    let overlap = b.min(d) >= a.max(c);
    let subject = usize::from(delta < 0.);
    let summary = if delta.abs() < 0.00005 {
        "Centres align on this axis".to_owned()
    } else {
        let name = &pair[subject].name;
        let qualifier = if overlap { "mostly " } else { "" };
        format!("{name} is {qualifier}{high}")
    };
    let mut bars = col().gap(4.).w(130.);
    let start = a.min(c);
    let scale = 130. / (b.max(d) - start).max(1e-6);
    for (i, [lo, hi]) in ranges.into_iter().enumerate() {
        bars = bars.child(
            el().size(130., 6.).radius(3.).fill(BORDER).child(
                el().absolute((lo - start) * scale, 0.)
                    .size(((hi - lo) * scale).max(1.), 6.)
                    .radius(3.)
                    .fill(ink(i)),
            ),
        );
    }
    col()
        .w_full()
        .gap(6.)
        .child(el().w_full().h(1.).fill(BORDER))
        .child(
            row()
                .w_full()
                .center_y()
                .justify_between()
                .child(txt(heading, 9.5, 700., MUTED))
                .child(
                    txt(format!("{} view ›", VIEWS[angle].0), 10., 600., PANEL_TEXT)
                        .py(6.)
                        .role("button")
                        .focusable(true)
                        .on_press(move |s: &mut AppState| view(&mut s.body, angle)),
                ),
        )
        .child(txt(summary, 14., 650., ink(subject)).w_full().wrap())
        .child(para(
            format!(
                "{} · centres {:.1} cm apart",
                if overlap {
                    "Ranges overlap"
                } else {
                    "Separate ranges"
                },
                delta.abs() * 100.
            ),
            11.,
            MUTED,
        ))
        .child(
            row()
                .w_full()
                .center_y()
                .justify_between()
                .child(txt(from, 10., 500., MUTED))
                .child(bars)
                .child(txt(to, 10., 500., MUTED)),
        )
}

fn limits(b: &Body) -> (f32, f32) {
    let axis = b.pair.axis;
    let [a, c] = [b.compare, b.selected].map(|id| interval(&catalog().parts[id.unwrap()], axis));
    let origin = b.pivot[axis];
    (
        (a[0].min(c[0]) - origin) * 1000.,
        (a[1].max(c[1]) - origin) * 1000.,
    )
}

fn level(b: &mut Body, value: f32) {
    b.plane = [-1, 2, 3][b.pair.axis];
    b.cut = value;
}

fn slices(b: &Body, pair: [&Part; 2]) -> El {
    let mut planes = row()
        .w_full()
        .center_y()
        .gap(3.)
        .child(eyebrow("SLICE").grow(1.));
    for (axis, name) in [(1, "Axial"), (2, "Coronal"), (0, "Sagittal")] {
        planes = planes.child(
            txt(name, 10.5, 600., PANEL_TEXT)
                .padding(6.)
                .radius(10.)
                .fill(if b.pair.axis == axis { BORDER_HI } else { CARD })
                .role("button")
                .label(format!("{name} slice"))
                .focusable(true)
                .on_press(move |s: &mut AppState| {
                    let b = &mut s.body;
                    b.pair.axis = axis;
                    let (lo, hi) = limits(b);
                    level(b, (lo + hi) * 0.5);
                }),
        );
    }
    let axis = b.pair.axis;
    let (lo, hi) = limits(b);
    let cut = b.cut.clamp(lo, hi);
    let position = b.pivot[axis] * 1000. + cut;
    let text = if b.plane == 0 {
        "Drag to section the model. Choose a view to reset.".to_owned()
    } else {
        let hit = pair.map(|p| {
            let [l, h] = interval(p, axis);
            (l * 1000. ..=h * 1000.).contains(&position)
        });
        match hit {
            [true, true] => "Within both structures’ bounds.".to_owned(),
            [false, false] => "Outside both structures’ bounds.".to_owned(),
            _ => format!("Within {} bounds only.", pair[usize::from(hit[1])].name),
        }
    };
    col()
        .w_full()
        .gap(5.)
        .padding(9.)
        .radius(12.)
        .fill(CARD)
        .child(planes)
        .child(slider(
            "compare-cut",
            "Slice level",
            cut,
            lo,
            hi,
            format!("{position:.1} mm"),
            202.,
            |s| s.body.cut,
            |s, v| level(&mut s.body, v),
        ))
        .child(para(text, 10.5, MUTED))
}

pub(super) fn panel(b: &Body) -> El {
    let mut list = col().w_full().gap(8.).child(
        row()
            .w_full()
            .center_y()
            .gap(6.)
            .child(eyebrow("COMPARE").grow(1.))
            .child(
                chip(if b.pair.collapsed { "⌄" } else { "⌃" }, false, |s| {
                    s.body.pair.collapsed = !s.body.pair.collapsed;
                })
                .label("Collapse or expand the comparison"),
            )
            .child(chip("×", false, |s| toggle(&mut s.body)).label("Close the comparison")),
    );
    if b.pair.collapsed {
        return list;
    }
    let complete = b.compare.is_some() && b.selected.is_some();
    let mut swap = txt("⇅", 15., 600., if complete { TEXT } else { MUTED })
        .px(10.)
        .radius(10.)
        .fill(CARD)
        .label("Swap the two structures");
    if complete {
        swap = swap
            .role("button")
            .focusable(true)
            .hover_fill(CARD_HI)
            .on_press(|s: &mut AppState| {
                let b = &mut s.body;
                std::mem::swap(&mut b.compare, &mut b.selected);
            });
    }
    list = list
        .child(field(b, 0))
        .child(row().w_full().justify_center().child(swap))
        .child(field(b, 1));
    if b.compare.is_none() && b.selected.is_none() {
        return list.child(lead("Choose two structures: muscles, bones, vessels, nerves, organs… The answer is calculated on the 3D model."));
    }
    list = list.child(views(b));
    let (Some(a), Some(c)) = (b.compare, b.selected) else {
        return list.child(lead("Choose the structure to compare."));
    };
    let pair = [a, c].map(|i| &catalog().parts[i]);
    if pair[0].detailed() != pair[1].detailed()
        || pair
            .iter()
            .any(|p| p.pack() == 25 || p.id.starts_with("MR-"))
    {
        return list.child(lead("These structures come from separate reference models. Their coordinates are not registered."));
    }
    list = list.child(slices(b, pair));
    for axis in [2, 1, 0] {
        list = list.child(relation(pair, axis));
    }
    list.child(para("Based on projected model bounds in anatomical position. Distances are between centres, not surface gaps.",10.5,MUTED))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compare_from_search_and_restore() {
        let mut s = AppState::new();
        let b = &mut s.body;
        b.only = Some(vec![0]);
        let camera = b.pose();
        toggle(b);
        let mut rt = rune::Runtime::new(
            s,
            |s, _| sheet(0., 0., 340., height(&s.body), panel(&s.body)),
            (340., 800.),
            rune::Env::new(true, 1.),
        );
        rt.frame(0.);
        rt.click(KEYS[0]);
        for (text, label) in [("femur", "Femur · Bones"), ("tibia", "Tibia · Bones")] {
            for ch in text.chars() {
                rt.key(rune::KeyEvent {
                    key: Key::Text(ch.to_string()),
                    mods: Default::default(),
                });
                rt.frame(0.);
            }
            rt.click_by_role("button", label);
        }
        let b = &rt.state.body;
        let selected = ids(b);
        assert_eq!(
            selected
                .iter()
                .map(|&i| catalog().parts[i].name.as_str())
                .collect::<Vec<_>>(),
            ["Right femur", "Right tibia"]
        );
        assert_eq!(b.only, Some(vec![0]));
        assert!(b.half < camera[3]);
        assert!(
            rt.overflow_warnings().is_empty(),
            "{:?}",
            rt.overflow_warnings()
        );
        rt.click_by_role("button", "Swap the two structures");
        assert_eq!(ids(&rt.state.body), [selected[1], selected[0]]);
        rt.click_by_role("button", "Coronal slice");
        assert_eq!(rt.state.body.plane, 3);
        rt.click_by_role("button", "Side");
        assert_eq!(rt.state.body.plane, 0);
        assert_eq!(rt.state.body.angles, [FRAC_PI_2, 0.]);
        rt.click_by_role("button", "Close the comparison");
        assert_eq!(rt.state.body.pose(), camera);
        assert_eq!(rt.state.body.only, Some(vec![0]));
        assert!(ids(&rt.state.body).is_empty());
    }

    #[test]
    fn grouped_search_follows_scene_pick() {
        let mut b = Body::new();
        toggle(&mut b);
        let left = catalog()
            .parts
            .iter()
            .position(|p| p.primary() && p.name == "Left tibia")
            .unwrap();
        choose(&mut b, left);
        b.pair.searches[1] = TextEdit::new("femur");
        let found = matches(&b, 1);
        assert_eq!(catalog().parts[found[0]].name, "Left femur");
        assert_eq!(found.iter().filter(|&&id| title(id) == "Femur").count(), 1);
    }
}
