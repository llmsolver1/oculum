//! All imaging studies share one header, search and return path.
use super::*;
#[derive(Clone, Copy, PartialEq, Default)]
enum Kind {
    #[default]
    Ct,
    Mri,
    Film,
    Exams,
    Sections,
}
const TABS: [(Kind, &str); 5] = [
    (Kind::Ct, "CT"),
    (Kind::Mri, "MRI"),
    (Kind::Film, "Chest X-ray"),
    (Kind::Exams, "Normal exams"),
    (Kind::Sections, "Real sections"),
];
#[derive(Default)]
pub(super) struct Workspace {
    pub active: bool,
    kind: Kind,
    search: TextEdit,
    searching: bool,
}
pub(super) fn open(s: &mut AppState) {
    select(s, s.body.imaging_ui.kind)
}
pub(super) fn close(b: &mut Body) {
    b.imaging_ui.active = false;
    b.imaging_ui.searching = false;
    b.volumes.active = false;
    b.scans.active = false;
    b.radiograph.active = false;
    b.sections.active = false;
    b.phone = phone::Sheet::None;
    b.resources = false;
}
fn select(s: &mut AppState, kind: Kind) {
    close(&mut s.body);
    s.body.other = false;
    s.body.adding = false;
    s.body.muscle.playing = false;
    s.body.imaging_ui.kind = kind;
    s.body.imaging_ui.active = true;
    match kind {
        Kind::Ct => volumes::open(s),
        Kind::Mri => scans::open(s),
        Kind::Film => radiograph::open(s),
        Kind::Sections => sections::open(s),
        Kind::Exams => exams::open(s),
    }
}
pub(super) fn key(b: &mut Body, k: &Key) -> bool {
    if b.imaging_ui.searching {
        if *k == Key::Escape {
            b.imaging_ui.searching = false;
            return true;
        }
        return false;
    }
    if volumes::key(b, k) || scans::key(b, k) {
        return true;
    }
    if *k == Key::Escape {
        close(b);
        return true;
    }
    false
}
fn search(s: &AppState, w: f32, h: f32) -> El {
    let panel_w = 704_f32.min(w - 20.);
    let query = s.body.imaging_ui.search.text.trim().to_lowercase();
    let mut list = col().w_full().gap(6.).child(para(
        "Choose an exam to find the structure on a scan or radiograph.",
        11.,
        PANEL_TEXT,
    ));
    if query.chars().count() < 2 {
        list = list.child(lead(
            "Type at least two letters to search annotated landmarks.",
        ));
    } else {
        let mut total = 0;
        for (kind, label, hits) in [
            (Kind::Ct, "CT", volumes::find(&query)),
            (Kind::Mri, "MRI", scans::find(&query)),
            (Kind::Film, "X-RAY", radiograph::find(&query)),
        ] {
            if hits.is_empty() {
                continue;
            }
            total += hits.len();
            list = list.child(eyebrow(format!("{label}  ·  {}", hits.len())));
            for (name, i, j) in hits {
                let exam = match kind {
                    Kind::Ct => volumes::study_title(i).to_owned(),
                    Kind::Mri => ["Brain", "Abdomen", "Right hip"]
                        .get(i)
                        .unwrap_or(&"MRI")
                        .to_string(),
                    _ => format!("Film {}", i + 1),
                };
                list = list.child(
                    row()
                        .w_full()
                        .min_h(37.)
                        .padding(8.)
                        .radius(10.)
                        .fill(CARD)
                        .hover_fill(CARD_HI)
                        .role("button")
                        .focusable(true)
                        .label(format!("{name} · {exam}"))
                        .child(txt(name, 12., 600., TEXT).min_w(0.).grow(1.).wrap())
                        .child(txt(exam, 10.6, 550., GOLD).max_w(panel_w * 0.36).wrap())
                        .on_press(move |s: &mut AppState| {
                            close(&mut s.body);
                            s.body.imaging_ui.active = true;
                            s.body.imaging_ui.kind = kind;
                            match kind {
                                Kind::Ct => volumes::jump(s, i, j),
                                Kind::Mri => scans::jump(s, i, j),
                                Kind::Film => radiograph::jump(s, i, j),
                                _ => {}
                            }
                        }),
                );
            }
        }
        if total == 0 {
            list = list.child(lead("No matching landmarks. Try another anatomical name."));
        }
    }
    let y = if w < 760. { 12. } else { 64. };
    el().absolute(0., 0.)
        .size(w, h)
        .child(
            el().absolute(0., 0.)
                .size(w, h)
                .fill(BG.alpha(0.78))
                .on_press(|s: &mut AppState| s.body.imaging_ui.searching = false),
        )
        .child(
            col()
                .absolute((w - panel_w) / 2., y)
                .w(panel_w)
                .max_h(h - y - 12.)
                .padding(14.)
                .gap(12.)
                .radius(17.)
                .fill(PANEL)
                .border(1., BORDER_HI)
                .role("dialog")
                .label("Search for a structure")
                .child(
                    row()
                        .w_full()
                        .gap(6.)
                        .center_y()
                        .child(
                            text_input(&s.body.imaging_ui.search, style(13., 500.))
                                .key("imaging-search")
                                .placeholder("Search for a structure…", MUTED)
                                .single_line()
                                .h(42.)
                                .grow(1.)
                                .min_w(0.)
                                .color(TEXT)
                                .on_edit(|s: &mut AppState| &mut s.body.imaging_ui.search),
                        )
                        .child(chip("Cancel", false, |s| {
                            s.body.imaging_ui.searching = false
                        })),
                )
                .child(rule_line())
                .child(scrollable(
                    "imaging-results".into(),
                    list.min_h(0.).scroll(ScrollSpec {
                        stick_bottom: false,
                    }),
                )),
        )
}
pub(super) fn view(s: &AppState, cx: &mut Cx<AppState>, w: f32, h: f32) -> El {
    let ui = &s.body.imaging_ui;
    if ui.kind == Kind::Ct && s.body.volumes.fullscreen {
        return volumes::view(s, cx, w, h);
    }
    let phone = w < 760.;
    let top = if phone { 95. } else { 126. };
    let mut header = row()
        .absolute(0., 0.)
        .w_full()
        .h(if phone { 44. } else { 64. })
        .center_y()
        .px(if phone { 8. } else { 26. });
    if !phone {
        header = header.child(atlas_brand()).child(el().grow(1.));
    }
    let mut nav = row()
        .gap(if phone{4.}else{CONTROL_GAP})
        .padding(4.)
        .radius(24.)
        .center_y()
        .fill(PANEL)
        .border(1., BORDER)
        .child(chip("Explore", false, |s| close(&mut s.body)))
        .child(chip("Imaging", true, |s| open(s)))
        .child(chip("Library", false, |s| {
            close(&mut s.body);
            library::open(s);
        }))
        .child(chip("Other", s.body.other, |s| {
            s.body.other = !s.body.other
        }));
    if !phone {
        nav = nav.child(chip("Offline", false, |s| {
            close(&mut s.body);
            offline::open(s);
        }));
    }
    header = header.child(nav);
    let mut tabs = row()
        .center_y()
        .gap(if phone{4.}else{CONTROL_GAP})
        .padding(4.)
        .radius(24.)
        .fill(PANEL)
        .border(1., BORDER)
        .child(
            el().role("button")
                .focusable(true)
                .label("Search for a structure")
                .h(32.)
                .px(if phone { 6. } else { 14. })
                .center()
                .radius(17.)
                .hover_fill(CARD_HI)
                .child(txt("Search", if phone { 10. } else { 12. }, 600., GOLD))
                .on_press(|s: &mut AppState, tx: &mut Tx| {
                    s.body.imaging_ui.search = TextEdit::new("");
                    s.body.imaging_ui.searching = true;
                    tx.focus_when_shown("imaging-search", true);
                }),
        );
    for (i, (kind, title)) in TABS.into_iter().enumerate() {
        let caption = if phone {
            ["CT", "MRI", "X-ray", "Exams", "Sections"][i]
        } else {
            title
        };
        tabs = tabs.child(
            chip(caption, ui.kind == kind, move |s| select(s, kind))
                .label(title)
                .px(if phone { 5. } else { 14. }),
        );
    }
    let height = h - top;
    let viewer = match ui.kind {
        Kind::Ct => volumes::view(s, cx, w, height),
        Kind::Mri => scans::view(s, w, height),
        Kind::Film => radiograph::view(s, w, height),
        Kind::Sections => sections::view(s, w, height),
        Kind::Exams => exams::view(s, w, height),
    };
    let mut root = el()
        .size(w, h)
        .fill(BG)
        .child(header)
        .child(
            row()
                .absolute(0., top - 50.)
                .w_full()
                .justify_center()
                .child(tabs),
        )
        .child(el().absolute(0., top).size(w, height).child(viewer));
    if ui.searching {
        root = root.child(search(s, w, h));
    }
    if s.body.other {
        root = root.child(menu::other(w, h));
    }
    root
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn all_imaging_tabs_open_within_the_workspace() {
        fn run<const W: usize, const H: usize>() {
            let mut s = AppState::new();
            open(&mut s);
            let mut rt = rune::Runtime::new(
                s,
                |s, cx| view(s, cx, W as f32, H as f32),
                (W as f32, H as f32),
                rune::Env::new(true, 1.),
            );
            rt.frame(0.);
            for (kind, name) in TABS {
                rt.click_by_role("button", name);
                rt.settle_all();
                rt.frame(0.);
                assert!(rt.state.body.imaging_ui.kind == kind, "{name}");
                let warnings = rt.overflow_warnings();
                assert!(warnings.is_empty(), "{W} {name} {warnings:?}");
            }
        }
        run::<320, 568>();
        run::<375, 667>();
        run::<1440, 900>();
    }
}
