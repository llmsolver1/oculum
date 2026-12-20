use super::*;
use rune::{Icon, icon};

#[derive(Default, Copy, Clone, PartialEq, Debug)]
pub(super) enum Sheet {
    #[default]
    None,
    Systems,
    Tools,
    Detail,
    Library,
    Imaging,
    More,
    Movement,
    Quiz,
    List,
    Layers,
    Compare,
    Add,
}

macro_rules! outline {
    ($name:ident, $path:literal) => {
        static $name: Icon = Icon {
            name: concat!("body-phone-", stringify!($name)),
            view: 24.,
            body: concat!(
                r#"<path fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" d=""#,
                $path, r#""/>"#
            ),
        };
    };
}
outline!(
    BONE,
    "M5 16L16 5C15 1 20 1 20 4C23 4 23 9 19 8L8 19C9 23 4 23 4 20C1 20 1 15 5 16Z"
);
outline!(CUBE, "M12 2L21 7V17L12 22L3 17V7ZM3 7L12 12L21 7M12 12V22");
outline!(
    SCAN,
    "M7 3H17Q21 3 21 7V17Q21 21 17 21H7Q3 21 3 17V7Q3 3 7 3ZM12 6V18M6 12H18M12 6A5 6 0 1 0 12 18A5 6 0 1 0 12 6"
);
outline!(
    BOOKS,
    "M2 4H6V21H2ZM8 4H12V21H8ZM14 5L18 4L22 20L18 21ZM2 9H6M8 16H12"
);
outline!(DOTS, "M4 12h2M5 11v2M11 12h2M12 11v2M18 12h2M19 11v2");
outline!(
    EYE,
    "M2 12Q12 -3 22 12Q12 27 2 12ZM12 9A3 3 0 1 0 12 15A3 3 0 1 0 12 9"
);
outline!(
    STACK,
    "M2 8L12 3L22 8L12 13ZM2 12L12 17L22 12M2 16L12 21L22 16"
);
outline!(
    TOOLS,
    "M3 3H10V10H3ZM14 3H21V10H14ZM3 14H10V21H3ZM17 14A3 3 0 1 0 17 20A3 3 0 1 0 17 14M19 19L22 22"
);
outline!(CLOSE, "M5 5L19 19M5 19L19 5");
outline!(
    SOUND,
    "M3 9H7L12 5V19L7 15H3ZM16 9Q19 12 16 15M19 6Q25 12 19 18"
);
outline!(MUTE, "M3 9H7L12 5V19L7 15H3ZM16 10L21 15M21 10L16 15");
outline!(
    STYLE,
    "M12 8A4 4 0 1 0 12 16A4 4 0 1 0 12 8M12 2V4M12 20V22M2 12H4M20 12H22M5 5L6 6M18 18L19 19M5 19L6 18M18 6L19 5"
);
outline!(UP, "M6 15L12 9L18 15");
outline!(DOWN, "M6 9L12 15L18 9");

pub(super) fn chevron(up: bool) -> El {
    icon(if up { &UP } else { &DOWN }, 18.).color(TEXT)
}
outline!(LIST, "M4 6H5M4 12H5M4 18H5M9 6H21M9 12H21M9 18H21");
outline!(SEARCH, "M10 3A7 7 0 1 0 10 17A7 7 0 1 0 10 3M15 15L21 21");
outline!(CUT, "M3 21L6 14L18 2L22 6L10 18ZM6 14L10 18M14 21H22");
outline!(
    FIT,
    "M3 9V3H9M15 3H21V9M21 15V21H15M9 21H3V15M12 8A4 4 0 1 0 12 16A4 4 0 1 0 12 8"
);

outline!(
    PAIR,
    "M9 6A6 6 0 1 0 9 18A6 6 0 1 0 9 6M15 6A6 6 0 1 0 15 18A6 6 0 1 0 15 6"
);

// Shared panels also dismiss themselves through the desktop visibility flags.
pub(super) fn current(b: &Body) -> Sheet {
    match b.phone {
        Sheet::Systems if !b.left => Sheet::None,
        Sheet::Library | Sheet::Imaging if !b.resources => Sheet::None,
        Sheet::List if !b.listing => Sheet::None,
        Sheet::Compare if !b.compare_mode => Sheet::None,
        Sheet::Add if !b.adding => Sheet::None,
        Sheet::Detail if b.selected.is_none() => Sheet::None,
        Sheet::Quiz if b.question.is_none() => Sheet::None,
        Sheet::Movement if b.muscle.motion.is_none() => Sheet::None,
        mode => mode,
    }
}

fn open(s: &mut AppState, mode: Sheet) {
    if mode == Sheet::Quiz && s.body.question.is_none() {
        learning::open(s);
        return;
    }
    let b = &mut s.body;
    b.phone = mode;
    b.resources = matches!(mode, Sheet::Library | Sheet::Imaging);
    b.listing = mode == Sheet::List;
    b.adding = false;
    if mode == Sheet::Compare && !b.compare_mode {
        compare::toggle(b);
    }
    if matches!(mode, Sheet::List | Sheet::Systems) {
        b.page = 0;
    }
    if mode == Sheet::Systems {
        b.left = true;
        b.search = TextEdit::new("");
    }
}

fn dismiss(s: &mut AppState) {
    s.phone_sheet=0;
    open(s, Sheet::None);
}

fn target(label: &'static str, action: impl Fn(&mut AppState) + 'static) -> El {
    row()
        .role("button")
        .label(label)
        .focusable(true)
        .center()
        .h(44.)
        .radius(22.)
        .press_fill(CARD_HI)
        .on_press(move |s: &mut AppState, tx: &mut Tx| {
            action(s);
            tx.instant();
        })
}

/// Shared five-tab phone navigation. It stays mounted when the Eye workspace is
/// open, so switching between the body atlas and the eye never removes the bar.
pub(crate) fn nav_bar(s: &AppState, w: f32, height: f32) -> El {
    let on_eye = !s.body.active;
    let mode = current(&s.body);
    let mut bar = row()
        .key("phone-nav")
        .w_full()
        .h(height)
        .px(5.)
        .center_y()
        .fill(INSET)
        .border_sides([1., 0., 0., 0.], BORDER);
    for (label, glyph, page) in [
        ("Explore", &CUBE, Sheet::None),
        ("Imaging", &SCAN, Sheet::Imaging),
        ("Library", &BOOKS, Sheet::Library),
        ("Other", &DOTS, Sheet::More),
    ] {
        let active = !on_eye
            && match page {
                Sheet::None => !matches!(mode, Sheet::Library | Sheet::Imaging | Sheet::More),
                Sheet::More => matches!(mode, Sheet::More | Sheet::Library),
                Sheet::Library => false,
                _ => page == mode,
            };
        let slots = if on_eye { 5.0 } else { 4.0 };
        bar = bar.child(tab(label, glyph, active, w, height, slots, move |s| {
            if !s.body.active {
                show_body(s);
                match page {
                    Sheet::Imaging => imaging::open(s),
                    Sheet::Library => library::open(s),
                    Sheet::None => open(s, Sheet::Systems),
                    _ => open(s, Sheet::More),
                }
                return;
            }
            if page == Sheet::Imaging {
                imaging::open(s);
                return;
            }
            if page == Sheet::Library {
                library::open(s);
                return;
            }
            let current_mode = current(&s.body);
            let next = match (page, current_mode) {
                (Sheet::None, Sheet::None) => Sheet::Systems,
                _ if page == current_mode => Sheet::None,
                _ => page,
            };
            open(s, next);
        }));
    }
    if on_eye {
        bar.child(tab("Eye", &EYE, true, w, height, 5.0, open_eye))
    } else {
        // On the whole-body atlas the masthead Eye tab switches workspaces; keeping the
        // bottom strip for study tools avoids a duplicate Eye control.
        bar
    }
}

fn tab(
    label: &'static str,
    glyph: &'static Icon,
    active: bool,
    w: f32,
    height: f32,
    slots: f32,
    action: impl Fn(&mut AppState) + 'static,
) -> El {
    let tall = height >= 54.;
    let ink = if active { TEXT } else { DIM };
    target(label, action)
        .w((w - 10.) / slots)
        .h((height - 2.).max(40.))
        .radius(10.)
        .child(
            col()
                .center()
                .gap(if tall { 3. } else { 1. })
                .child(icon(glyph, if tall { 20. } else { 18. }).color(ink))
                .child(txt(label, if tall { 9.3 } else { 8.8 }, 600., ink)),
        )
}

fn segment(name: &'static str, active: bool, action: impl Fn(&mut AppState) + 'static) -> El {
    target(name, action).child(
        el().h(36.)
            .px(8.)
            .center()
            .radius(18.)
            .fill(if active { TEXT } else { Color::TRANSPARENT })
            .child(txt(name, 9.8, 600., if active { BG } else { MUTED })),
    )
}

fn header(s: &AppState, w: f32) -> El {
    let slice = s.body.plane != 0;
    // Row 1: atlas mobile masthead (brand mark, Body/Eye tabs, search, help, More).
    let mast = crate::shell::chrome::masthead(s, w).absolute(0.0, 0.0);
    // Row 2: compact study controls retained as floating glass pills (Systems tray, 3D/Slice,
    // model style, sound). Positioned below the 52 pt masthead.
    let mut bar = row()
        .absolute(0., 54.)
        .w_full()
        .h(40.)
        .center_y()
        .px(8.)
        .child(
            target("Systems", |s| open(s, Sheet::Systems))
                .px(8.)
                .gap(4.)
                .h(36.)
                .radius(18.)
                .fill(PANEL.alpha(0.82))
                .border(1., BORDER)
                .hover_fill(CARD_HI)
                .child(icon(&STACK, 16.).color(TEXT))
                .child(txt("Systems", 10.2, 550., TEXT)),
        )
        .child(el().grow(1.))
        .child(
            row()
                .gap(3.)
                .px(3.)
                .radius(21.)
                .fill(PANEL.alpha(0.82))
                .border(1., BORDER)
                .child(segment("3D view", !slice, |s| slice::set(&mut s.body, 0)))
                .child(segment("Slice view", slice, |s| {
                    if s.body.plane == 0 {
                        slice::set(&mut s.body, 2);
                    }
                })),
        )
        .child(el().grow(1.));
    // Model style lives in the labelled More sheet; an unlabelled icon here
    // used to turn the whole phone screen yellow/ivory on an accidental tap.
    for (name, glyph, action) in [
        ("Toggle sound", if s.sound { &SOUND } else { &MUTE }, |s: &mut AppState| {
            s.sound = !s.sound;
            if s.sound {
                crate::picking::tick();
            }
        }),
    ] {
        bar = bar.child(
            target(name, action).w(40.).child(
                el().size(34., 34.)
                    .radius(17.)
                    .center()
                    .fill(PANEL.alpha(0.82))
                    .border(1., BORDER)
                    .child(icon(glyph, 17.).color(TEXT)),
            ),
        );
    }
    el().absolute(0., 0.).size(w, 98.).child(mast).child(bar)
}

fn scene_controls(b: &Body, w: f32) -> El {
    let title = if b.orbit {
        "Orbit"
    } else {
        SYSTEMS[b.system].0
    };
    let tint = if b.system == 1 {
        Color::srgb(LAYERS[1].2)
    } else {
        GOLD
    };
    let compact = w < 360. && title.len() > 12;
    let mut list = target("Structures", |s| open(s, Sheet::List))
        .px(9.)
        .min_w(44.)
        .gap(4.)
        .fill(CARD)
        .child(icon(&LIST, 16.).color(TEXT));
    if !compact {
        list = list.child(txt(b.visible().len().to_string(), 9.5, 600., TEXT));
    }
    let mut layers = target(title, |s| open(s, Sheet::Layers))
        .grow(1.)
        .min_w(0.)
        .gap(5.)
        .fill(tint.alpha(0.16))
        .border(1., tint.alpha(0.55));
    if !compact {
        layers = layers.child(el().size(9., 9.).radius(5.).fill(tint));
    }
    row()
        .key("phone-scene")
        .absolute(12., 104.)
        .w(w - 24.)
        .h(54.)
        .px(5.)
        .gap(4.)
        .center_y()
        .radius(27.)
        .fill(PANEL_HEAD.alpha(0.94))
        .border(1., BORDER)
        .child(
            layers
                .child(txt(title, if compact { 10.8 } else { 12.5 }, 550., TEXT))
                .child(icon(&DOWN, 14.).color(MUTED)),
        )
        .child(
            target("Add to scene", add_to_scene)
                .w(44.)
                .fill(if b.adding { ACCENT_DIM } else { CARD })
                .child(icon(&SEARCH, 17.).color(if b.adding { GOLD } else { TEXT })),
        )
        .child(
            target("Compare", |s| open(s, Sheet::Compare))
                .w(44.)
                .fill(if b.compare_mode { ACCENT_DIM } else { CARD })
                .child(icon(&PAIR, 18.).color(TEXT)),
        )
        .child(list)
}

fn add_to_scene(s: &mut AppState) {
    open(s, Sheet::Add);
    add::open(s);
}

fn shortcuts(s: &AppState, w: f32, y: f32, tools: bool) -> El {
    let b = &s.body;
    let context = if b.question.is_some() {
        Some(("Quiz", Sheet::Quiz))
    } else if b.compare_mode {
        Some(("Compare", Sheet::Compare))
    } else if b.muscle.motion.is_some() {
        Some(("Movement", Sheet::Movement))
    } else if b.selected.is_some() {
        Some(("Inspect", Sheet::Detail))
    } else {
        None
    };
    let mut bar = row()
        .key("phone-shortcuts")
        .absolute(10., y)
        .w(w - 20.)
        .center_y()
        .child(el().grow(1.));
    if s.dissect {
        bar = bar.child(
            target("Stop dissecting", |s| s.dissect = false)
                .px(12.)
                .fill(GOLD)
                .child(txt("End dissection", 10., 600., BG)),
        );
    } else if let Some((label, page)) = context {
        bar = bar.child(
            target(label, move |s| open(s, page))
                .px(12.)
                .fill(PANEL)
                .border(1., BORDER)
                .child(txt(label, 10.4, 600., TEXT)),
        );
    }
    bar.child(el().grow(1.)).child(
        target("Scene tools", move |s| {
            open(s, if tools { Sheet::None } else { Sheet::Tools })
        })
        .size(46., 46.)
        .radius(23.)
        .fill(INSET)
        .border(1., if tools { GOLD } else { BORDER })
        .child(
            icon(if tools { &CLOSE } else { &TOOLS }, 22.).color(if tools { GOLD } else { TEXT }),
        ),
    )
}

fn item(label: &'static str, glyph: &'static Icon, action: impl Fn(&mut AppState) + 'static) -> El {
    target(label, action)
        .w_full()
        .justify_start()
        .px(14.)
        .gap(12.)
        .radius(12.)
        .hover_fill(CARD)
        .child(icon(glyph, 18.).color(MUTED))
        .child(txt(label, 11.4, 600., TEXT))
}

fn tools(s: &AppState) -> El {
    let mut menu = col()
        .w_full()
        .child(item(
            if s.dissect {
                "Stop dissecting"
            } else {
                "Dissect"
            },
            &CUT,
            |s| {
                s.body.question = None;
                if s.body.compare_mode {
                    compare::toggle(&mut s.body);
                }
                s.dissect = !s.dissect;
                dismiss(s);
            },
        ))
        .child(item("Recentre on the front view", &FIT, |s| {
            let ids = s.body.visible();
            if !ids.is_empty() {
                s.body.focus(&ids);
            }
            s.body.angles = [0.; 2];
            dismiss(s);
        }))
        .child(item("Structures", &LIST, |s| open(s, Sheet::List)))
        .child(item("Compare structures", &PAIR, |s| {
            open(s, Sheet::Compare)
        }));
    if s.body.plane != 0 {
        menu = menu.child(item("Flip slice", &SCAN, |s| {
            slice::flip(&mut s.body);
            dismiss(s);
        }));
    }
    if !s.body.hidden.is_empty() {
        menu = menu.child(item("Undo removal", &EYE, |s| {
            if let Some(id) = s.body.hidden.pop() {
                if let Some(group) = &mut s.body.only {
                    group.push(id);
                }
            }
        }));
    }
    menu.child(
        item("Add to scene", &SEARCH, add_to_scene).fill(if s.body.adding {
            ACCENT_DIM
        } else {
            CARD
        }),
    )
}

fn more() -> El {
    let mut views = row().w_full().gap(4.);
    for (i, label) in ["Front", "Side", "Back"].into_iter().enumerate() {
        views = views.child(
            target(label, move |s| {
                s.body.fly(0.);
                s.body.angles = [i as f32 * std::f32::consts::FRAC_PI_2, 0.];
                dismiss(s);
            })
            .grow(1.)
            .fill(CARD)
            .child(txt(label, 10.5, 600., TEXT)),
        );
    }
    let mut zoom = row().w_full().gap(4.);
    for (label, factor) in [("Zoom out", 1.25), ("Zoom in", 0.8)] {
        zoom = zoom.child(
            target(label, move |s| {
                s.body.interrupt();
                s.body.half = (s.body.half * factor).clamp(0.002, 3.);
            })
            .grow(1.)
            .fill(CARD)
            .child(txt(label, 10.5, 600., TEXT)),
        );
    }
    col()
        .w_full()
        .gap(4.)
        .child(menu::more())
        .child(rule_line())
        .child(item("Layers", &STACK, |s| open(s, Sheet::Layers)))
        .child(item("Scene tools", &TOOLS, |s| open(s, Sheet::Tools)))
        .child(zoom)
        .child(views)
}

fn drawer_height(mode: Sheet, bottom: f32, b: &Body, content_h: Option<f32>) -> f32 {
    match mode {
        Sheet::Systems if !b.active => bottom - TOPBAR_H - 8.,
        Sheet::Systems if b.plane != 0 => content_h
            .map_or(bottom - 58., |h| (h + 44. + 12. + 2.).ceil().min(bottom - 58.)),
        Sheet::Tools => {
            236. + 44. * (usize::from(b.plane != 0) + usize::from(!b.hidden.is_empty())) as f32
        }
        Sheet::Detail | Sheet::Movement => bottom * 0.56,
        Sheet::More => bottom - 58.,
        _ => bottom * 0.74 + 1.,
    }
    .min(bottom - 8.)
}
fn drawer(mode: Sheet, content: El, w: f32, bottom: f32, b: &Body, height: f32) -> El {
    let popup = mode == Sheet::Tools;
    let width = match mode {
        Sheet::Tools => (w - 20.).min(280.),
        Sheet::Library => (w - 16.).max(320.).min(w),
        _ => w - 16.,
    };
    let mut panel = col()
        .key(format!("phone-panel-{mode:?}"))
        .absolute(
            if popup {
                w - width - 10.
            } else {
                (w - width) / 2.
            },
            bottom - height - if b.active {0.}else{TOPBAR_H},
        )
        .size(width, height)
        .radius(19.)
        .clip_rounded(19.)
        .fill(PANEL_HEAD.alpha(if popup { 0.97 } else { 0.87 }))
        .border(1., BORDER)
        .shadow(6., 22., BG.alpha(0.42));
    if !popup {
        panel = panel.child(
            target("Close drawer", dismiss)
                .w_full()
                .min_h(44.)
                .child(el().size(38., 5.).radius(3.).fill(DIM))
                .on_drag(|s: &mut AppState, d: &mut Drag, tx: &mut Tx| {
                    if matches!(d.phase, Phase::Up) && !d.cancelled() && d.dy > 24. {
                        dismiss(s);
                        tx.instant();
                    }
                }),
        );
    }
    panel.child(scrollable(
        format!("drawer-{mode:?}"),
        col()
            .key(format!("phone-{mode:?}"))
            .grow(1.)
            .min_h(0.)
            .w_full()
            .scroll(ScrollSpec {
                stick_bottom: false,
            })
            .px(if popup { 6. } else { 12. })
            .pt(if popup { 8. } else { 0. })
            .pb(if popup { 8. } else { 12. })
            .child(content),
    ))
}

pub(super) fn systems_drawer(b:&Body,w:f32,h:f32,contents:El)->El{
    let bottom = h - FOOTER_H - 8.;
    drawer(Sheet::Systems,contents,w,bottom,b,drawer_height(Sheet::Systems,bottom,b,None))
}

pub(super) fn view(mut root: El, s: &AppState, w: f32, h: f32, cx: &Cx<AppState>) -> El {
    let b = &s.body;
    let mode = current(b);
    let bottom = h - 56.;
    let shortcuts_y = bottom - 54.;
    let mut controls = el()
        .key("phone-controls")
        .absolute(0., 0.)
        .size(w, h)
        .child(header(s, w));
    if b.plane != 0 && !b.compare_mode {
        controls = controls.child(slice::controls(b, w, h, 0.));
    } else if b.system != 0 || b.only.is_some() || b.orbit {
        controls = controls.child(scene_controls(b, w));
    }
    root = root.child(if mode == Sheet::None {
        controls
    } else {
        controls.inert()
    });
    let content = match mode {
        Sheet::None => None,
        Sheet::Systems => Some(explore(s)),
        Sheet::Layers => Some(tree::layers(b)),
        Sheet::Compare => Some(compare::panel(b)),
        Sheet::Add => Some(add::panel(b)),
        Sheet::Detail => b.selected.map(|i| details(b, i)),
        Sheet::Tools => Some(tools(s)),
        Sheet::Library => Some(credits()),
        Sheet::Imaging => None,
        Sheet::List => Some(structure_list(b)),
        Sheet::Quiz => b.question.map(|_| learning::view(b)),
        Sheet::Movement => b.muscle.motion.map(|_| muscles::controller(b)),
        Sheet::More => Some(more()),
    };
    if let Some(content) = content {
        let popup = mode == Sheet::Tools;
        let edge = if popup { shortcuts_y - 5. } else { bottom - 8. };
        let height = drawer_height(mode, edge, b, cx.layout_size("system-browser").map(|s| s[1]));
        root = root
            .child(
                el().absolute(0., 0.)
                    .key("phone-scrim")
                    // Leave the scroll viewport out of the dismiss target:
                    // a swipe may start in the gap between two menu items.
                    .size(
                        w,
                        if popup {
                            bottom
                        } else {
                            edge - height
                        },
                    )
                    .fill(BG.alpha(0.12))
                    .on_press(|s: &mut AppState, tx: &mut Tx| {
                        dismiss(s);
                        tx.instant();
                    }),
            )
            .child(drawer(
                mode,
                content,
                w,
                edge,
                b,
                height,
            ));
    }
    if matches!(mode, Sheet::None | Sheet::Tools) {
        root = root.child(shortcuts(s, w, shortcuts_y, mode == Sheet::Tools));
    }
    root.child(nav_bar(s, w, 56.).absolute(0., bottom))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Runtime, TouchPhase};

    fn phone<const W: usize, const H: usize>() -> Runtime<AppState> {
        let mut s = AppState::new();
        show_body(&mut s);
        let mut rt = Runtime::new(
            s,
            |s, cx| view(el().size(W as f32, H as f32), s, W as f32, H as f32, cx),
            (W as f32, H as f32),
            rune::Env::new(true, 2.),
        );
        rt.frame(1. / 60.);
        rt
    }

    #[test]
    fn mobile_touch_navigation() {
        for mut rt in [phone::<320, 568>(), phone::<375, 667>()] {
            let mut time = 0.;
            let mut tap = |rt: &mut Runtime<AppState>, label: &str| {
                let e = rt
                    .elements()
                    .into_iter()
                    .find(|e| !e.inert && e.label.as_deref() == Some(label))
                    .unwrap_or_else(|| panic!("missing {label}"));
                let [x, y, w, h] = e.visible;
                assert!(w >= 44. && h >= 32., "{label}: {:?}", e.visible);
                for phase in [TouchPhase::Started, TouchPhase::Ended] {
                    time += 0.06;
                    rt.touch(1, phase, x + w / 2., y + h / 2., time);
                    rt.frame(1. / 60.);
                }
                rt.settle_all();
                rt.frame(1. / 60.);
                let warnings = rt.overflow_warnings();
                assert!(warnings.is_empty(), "after {label}: {warnings:?}");
            };
            tap(&mut rt, "Systems");
            tap(&mut rt, "Muscles");
            assert_eq!(rt.state.body.system, 1);
            tap(&mut rt, "Structures");
            tap(&mut rt, "Close drawer");
            let camera = (rt.state.body.angles, rt.state.body.half, rt.state.body.pan);
            tap(&mut rt, "Slice view");
            assert_eq!(rt.state.body.plane, 2);
            let axial = rt.state.body.cut;
            tap(&mut rt, "Previous slice");
            assert_eq!(rt.state.body.cut, axial - 3.);
            tap(&mut rt, "Coronal");
            let b = &rt.state.body;
            let (front, back) =
                b.visible()
                    .iter()
                    .fold((f32::NEG_INFINITY, f32::INFINITY), |(hi, lo), &id| {
                        let bounds = catalog().parts[id].bounds;
                        (hi.max(bounds[1][2]), lo.min(bounds[0][2]))
                    });
            let posterior_mm = (front + back) * 500. - (b.pivot[2] * 1000. + b.cut);
            assert!((posterior_mm - 25.).abs() <= 0.5);
            tap(&mut rt, "Axial");
            assert_eq!(rt.state.body.cut, axial - 3.);
            tap(&mut rt, "Sagittal");
            assert_eq!(rt.state.body.plane, -1);
            let cut = rt.state.body.cut;
            tap(&mut rt, "Next slice");
            assert_eq!(rt.state.body.cut, cut + 3.);
            tap(&mut rt, "Scene tools");
            tap(&mut rt, "Flip slice");
            assert_eq!(rt.state.body.plane, 1);
            tap(&mut rt, "3D view");
            assert_eq!(
                (rt.state.body.angles, rt.state.body.half, rt.state.body.pan),
                camera
            );
            tap(&mut rt, "Compare");
            assert_eq!(current(&rt.state.body), Sheet::Compare);
            tap(&mut rt, "Other");
            assert_eq!(current(&rt.state.body), Sheet::More);
            let (w, h) = rt.viewport();
            rt.touch(1, TouchPhase::Started, w / 2., h - 90., time + 0.2);
            rt.touch(1, TouchPhase::Moved, w / 2., h - 130., time + 0.25);
            rt.touch(1, TouchPhase::Moved, w / 2., 200., time + 0.35);
            rt.touch(1, TouchPhase::Ended, w / 2., 200., time + 0.4);
            rt.settle_all();
            rt.frame(1. / 60.);
            let zoom = rt
                .elements()
                .into_iter()
                .find(|e| e.label.as_deref() == Some("Zoom in"))
                .expect("Zoom in after scrolling Other");
            assert!(
                zoom.visible[3] >= 44.,
                "zoom target on {w}: {:?} visible {:?}",
                zoom.rect,
                zoom.visible
            );
        }
    }

    #[test]
    fn mobile_drawers_fit() {
        for mut rt in [phone::<320, 568>(), phone::<375, 667>()] {
            let (w, _) = rt.viewport();
            for mode in [
                Sheet::None,
                Sheet::Systems,
                Sheet::Layers,
                Sheet::List,
                Sheet::Detail,
                Sheet::Tools,
                Sheet::More,
                Sheet::Movement,
                Sheet::Library,
                Sheet::Imaging,
                Sheet::Compare,
                Sheet::Quiz,
            ] {
                rt.update(|s, tx| {
                    if mode == Sheet::None {
                        s.body.load_system(2);
                    }
                    if mode == Sheet::Detail {
                        s.body.selected = Some(0);
                    }
                    if mode == Sheet::Movement {
                        s.body.muscle.motion = Some(0);
                    }
                    open(s, mode);
                    tx.instant();
                });
                rt.frame(1. / 60.);
                let warnings = rt.overflow_warnings();
                assert!(warnings.is_empty(), "{mode:?} at {w}: {warnings:?}");
                let elements = rt.elements();
                for e in &elements {
                    let [x, _, width, _] = e.rect;
                    assert!(
                        x >= 0. && x + width <= w + 0.1 && !e.text_cut,
                        "{mode:?} {:?} {:?} {:?}",
                        e.label,
                        e.text,
                        e.rect
                    );
                    if e.text.is_some() && e.visible[3] > 0. {
                        assert!(
                            width <= e.visible[2] + 0.1,
                            "{mode:?} {:?} {:?} {:?}",
                            e.text,
                            e.rect,
                            e.visible
                        );
                    }
                }
            }
        }
    }
}
