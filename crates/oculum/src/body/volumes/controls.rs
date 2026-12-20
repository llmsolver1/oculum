use super::*;

fn group() -> El {
    row()
        .gap(CONTROL_GAP)
        .h(38.)
        .padding(3.)
        .radius(19.)
        .center_y()
        .fill(PANEL)
        .border(1., BORDER)
}

fn segment(
    name: &'static str,
    w: f32,
    active: bool,
    action: impl Fn(&mut Volumes) + 'static,
) -> El {
    let selected = Color::srgb(0xededed);
    el().size(w, 30.)
        .radius(15.)
        .center()
        .role("button")
        .focusable(true)
        .fill(if active { selected } else { PANEL })
        .hover_fill(if active { selected } else { CARD_HI })
        .child(txt(name, 11., 550., if active { BG } else { MUTED }))
        .on_press(move |s: &mut AppState| action(&mut s.body.volumes))
}

impl Volumes {
    fn regions(&self, wide: bool) -> El {
        let mut bar = group();
        let mut other = true;
        if wide {
            for (i, name, w) in [
                (THORAX, "Thorax", 72.),
                (0, "Abdomen & pelvis", 140.),
                (2, "Heart", 62.),
                (3, "Ribs", 52.),
            ] {
                let active = self.study.file == STUDIES[i].file;
                other &= !active;
                bar = bar.child(segment(name, w-CONTROL_GAP, active, move |v| v.select(&STUDIES[i])));
            }
        }
        bar.child(
            segment(
                if wide { "More ▾" } else { "Region ▾" },
                82.,
                wide && other,
                |v| v.picking = true,
            )
            .label(format!("CT · {} ▾", self.study.title)),
        )
    }

    fn planes(&self, small: bool) -> El {
        let mut bar = group();
        for (i, name) in PLANES.into_iter().enumerate() {
            bar = bar.child(segment(
                name,
                if small { 58. } else { [54., 70., 70.][i] },
                self.plane == i,
                move |v| v.plane = i,
            ));
        }
        bar
    }

    fn windows(&self, small: bool) -> El {
        let mut bar = group();
        for (i, (mut name, width, level)) in WINDOWS.into_iter().enumerate() {
            if i == 0 {
                if small {
                    name = "Soft";
                } else if self.study.file == STUDIES[THORAX].file {
                    name = "Mediastinum";
                }
            }
            bar = bar.child(segment(
                name,
                if small { 45. } else { [104., 58., 52.][i] },
                (width, level) == (self.width, self.level),
                move |v| {
                    v.width = width;
                    v.level = level;
                },
            ));
        }
        bar
    }

    fn toggles(&self, small: bool) -> El {
        let width = if small { 58. } else { 72. };
        row()
            .gap(6.)
            .child(group().child(segment("Colours", width, self.colours, |v| {
                v.colours = !v.colours
            })))
            .child(
                group().child(segment("Detailed", width, self.detailed, |v| {
                    v.detailed = !v.detailed
                })),
            )
    }

    pub(super) fn header_height(&self, w: f32) -> f32 {
        if w >= 1030. {
            89.
        } else if w >= 735. {
            108.
        } else {
            144.
        }
    }

    pub(super) fn header(&self, w: f32) -> El {
        let single = w >= 1030.;
        let wide = w >= 1430.;
        let small = w < 735.;
        let compact = w < 420.;
        let title_space = if wide {
            w - 1072.
        } else if single {
            w - 746.
        } else {
            w - 8.
        };
        let title_size = (title_space / (self.study.title.len() as f32 * 0.66))
            .clamp(15., if small { 23. } else { 31. });
        let hero = col()
            .absolute(4., if single { 7. } else { 1. })
            .gap(if single { 7. } else { 2. })
            .child(eyebrow("MULTIPLANAR CT  ·  1.5 MM").color(GOLD))
            .child(txt(self.study.title, title_size, 730., TEXT));
        let mut head = el()
            .size(w, self.header_height(w))
            .min_h(self.header_height(w))
            .child(hero);
        if small {
            head = head
                .child(
                    row()
                        .absolute(0., 54.)
                        .w(w)
                        .justify_between()
                        .child(self.regions(false))
                        .child(self.planes(compact)),
                )
                .child(
                    row()
                        .absolute(0., 98.)
                        .w(w)
                        .justify_between()
                        .child(self.windows(compact))
                        .child(self.toggles(compact)),
                );
        } else {
            let bar_width = if wide { 1056. } else { 730. };
            head = head.child(
                row()
                    .absolute(w - bar_width, if single { 37. } else { 60. })
                    .w(bar_width)
                    .justify_between()
                    .center_y()
                    .child(self.regions(wide))
                    .child(self.planes(false))
                    .child(self.windows(false))
                    .child(self.toggles(false)),
            );
        }
        head
    }

    pub(super) fn picker(&self, w: f32, h: f32) -> El {
        let width = (w - 20.).min(440.);
        let mut list = col()
            .absolute((w - width) / 2., 4.)
            .size(width, h - 8.)
            .gap(5.)
            .scroll(ScrollSpec {
                stick_bottom: false,
            })
            .child(
                row()
                    .w(width - 12.)
                    .min_h(44.)
                    .center_y()
                    .justify_between()
                    .child(eyebrow("CHOOSE A CT STUDY"))
                    .child(button("Close", false, |s| s.body.volumes.picking = false)),
            );
        for study in STUDIES {
            let current = self.study.file == study.file;
            list = list.child(
                row()
                    .w(width - 12.)
                    .min_h(44.)
                    .px(10.)
                    .center_y()
                    .justify_between()
                    .role("button")
                    .focusable(true)
                    .radius(11.)
                    .fill(PANEL)
                    .hover_fill(CARD)
                    .border(1., if current { GOLD } else { BORDER })
                    .child(txt(
                        study.title,
                        11.5,
                        600.,
                        if current { GOLD } else { TEXT },
                    ))
                    .child(txt(
                        format!("{:.1} MB", study.bytes as f32 / 1e6),
                        10.,
                        500.,
                        MUTED,
                    ))
                    .on_press(move |s: &mut AppState| s.body.volumes.select(study)),
            );
        }
        scrollable("ct-study-picker".into(), list)
    }

    pub(super) fn colour(&self, i: usize) -> Color {
        let name = self.study.points[i].0;
        let rgb = if name.contains("lung") {
            0xe4a1ac
        } else if name == "Trachea" {
            0x87c9de
        } else if matches!(name, "Heart" | "Aorta") {
            0xce606c
        } else {
            [0xe5cc8d, 0xda8b76, 0x92c9c1, 0xc0adcf][i % 4]
        };
        Color::srgb(rgb)
    }

    fn adjustments(&self, w: f32) -> El {
        let [x, y, z] = self.study.size;
        col()
            .w(w)
            .gap(7.)
            .child(txt(
                format!("{x} × {y} × {z}  ·  1.5 mm isotropic"),
                11.,
                550.,
                MUTED,
            ))
            .child(stepped_slider(
                "ct-width",
                "Width",
                self.width as f32,
                40.,
                3000.,
                format!("{} HU", self.width),
                w,
                10.,
                |s| s.body.volumes.width as f32,
                |s, n| s.body.volumes.width = n.round() as i32,
            ))
            .child(stepped_slider(
                "ct-level",
                "Level",
                self.level as f32,
                -1000.,
                1500.,
                format!("{} HU", self.level),
                w,
                5.,
                |s| s.body.volumes.level as f32,
                |s, n| s.body.volumes.level = n.round() as i32,
            ))
    }

    pub(super) fn details(&self, w: f32, phone: bool) -> El {
        let mut content = col().w(w).gap(12.);
        if !phone {
            content=content.child(col().w(w).gap(8.).padding(14.).radius(14.).fill(PANEL_HEAD).border(1.,BORDER)
                .child(txt("Tap a structure",15.5,600.,TEXT))
                .child(para("Scroll or ↑ ↓ to move through slices. A, S, C switch to axial, sagittal or coronal. Tap the scan to inspect a point.",12.,PANEL_TEXT)));
        }
        if self.detailed {
            content = content.child(self.adjustments(w));
        }
        let query = self.search.text.trim().to_lowercase();
        let mut search = row().w(w).center_y().gap(6.).child(
            text_input(&self.search, style(11.5, 500.))
                .key("ct-search")
                .label("Search for a structure")
                .placeholder("Search for a structure…", DIM)
                .single_line()
                .grow(1.)
                .min_w(0.)
                .h(39.)
                .padding(10.)
                .fill(CARD)
                .radius(11.)
                .border(1., BORDER_HI)
                .color(TEXT)
                .on_edit(|s: &mut AppState| &mut s.body.volumes.search),
        );
        if !query.is_empty() {
            search = search.child(icon_button("×", false, |s| {
                s.body.volumes.search = TextEdit::new("")
            }));
        }
        content = content
            .child(search)
            .child(eyebrow("STUDY LANDMARKS").color(GOLD));
        let thorax = self.study.file == STUDIES[THORAX].file;
        let mut rows = col().w(w);
        let mut found = false;
        let mut previous = "";
        for (i, &(name, point)) in self.study.points.iter().enumerate() {
            if !name.to_lowercase().contains(&query) {
                continue;
            }
            found = true;
            if thorax {
                let group = match name {
                    "Heart" | "Aorta" => "HEART AND MEDIASTINUM",
                    "Sternum" => "BONES",
                    _ => "LUNGS AND AIRWAYS",
                };
                if group != previous {
                    rows = rows.child(
                        row()
                            .min_h(if previous.is_empty() { 22. } else { 36. })
                            .center_y()
                            .child(eyebrow(group).color(MUTED)),
                    );
                    previous = group;
                }
            }
            let active = self.marker && self.cursor == point;
            let mut item = row()
                .w(w)
                .min_h(if phone { 39. } else { 32. })
                .px(6.)
                .gap(9.)
                .center_y()
                .radius(8.)
                .role("button")
                .focusable(true)
                .hover_fill(CARD_HI)
                .child(el().size(10., 10.).radius(5.).fill(self.colour(i)))
                .child(txt(name, 11.8, 500., if active { GOLD } else { PANEL_TEXT }).grow(1.))
                .on_press(move |s: &mut AppState| s.body.volumes.landmark(point));
            if active {
                item = item.fill(CARD);
            }
            if self.detailed {
                item = item.child(txt(format!("{}", point[self.axis()] + 1), 10., 500., MUTED));
            }
            rows = rows.child(item);
        }
        if !found {
            rows = rows.child(para("No matching landmarks in this study.", 11., MUTED));
        }
        content.child(rows).child(rule_line())
            .child(para("Turn on Colours to show landmarks on their exact slices. HU values are approximate.",10.5,MUTED))
            .child(txt("TotalSegmentator · J. Wasserthal ↗",11.,600.,GOLD).role("button")
                .on_press(|_:&mut AppState,tx:&mut Tx|{let _=tx.open_url("https://doi.org/10.5281/zenodo.10047263");}))
            .child(txt("Adapted under CC BY 4.0 ↗",11.,600.,GOLD).role("button")
                .on_press(|_:&mut AppState,tx:&mut Tx|{let _=tx.open_url("https://creativecommons.org/licenses/by/4.0/");}))
    }

    pub(super) fn sidebar(&self, x: f32, w: f32, h: f32) -> El {
        el().absolute(x, 4.)
            .size(w, h)
            .radius(18.)
            .fill(PANEL)
            .border(1., BORDER)
            .child(scrollable(
                format!("ct-inspector-{}", self.study.file),
                col()
                    .absolute(14., 14.)
                    .size(w - 20., h - 28.)
                    .scroll(ScrollSpec {
                        stick_bottom: false,
                    })
                    .child(self.details(w - 40., false)),
            ))
    }
}
