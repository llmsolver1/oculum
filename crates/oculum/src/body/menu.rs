use super::*;

fn item(label: &'static str, action: impl Fn(&mut AppState) + 'static) -> El {
    row()
        .w_full()
        .h(39.)
        .center_y()
        .px(10.)
        .gap(10.)
        .radius(9.)
        .role("button")
        .label(label)
        .focusable(true)
        .hover_fill(CARD_HI)
        .child(txt(label, 12., 550., TEXT).grow(1.))
        .child(txt("›", 15., 500., MUTED))
        .on_press(move |s: &mut AppState, tx: &mut Tx| {
            tx.instant();
            if s.body.imaging_ui.active {
                imaging::close(&mut s.body);
            }
            s.body.other = false;
            s.body.tools = false;
            s.body.phone = phone::Sheet::None;
            action(s);
        })
}

pub(super) fn more() -> El {
    col()
        .w_full()
        .gap(3.)
        .child(item("Quiz", learning::open))
        .child(item("Imaging quiz", practice::open))
        .child(item("Plates", plates::open))
        .child(item("Illustrated sections", |s| micro::open(s, 0, 0)))
        .child(item("Dissection · historical atlas", archive::open))
        .child(item("Imaging / 3D", crate::eye::mri::open))
        .child(item("Voxel anatomy", voxels::open))
        .child(item("Offline", offline::open))
        .child(item("Eye simulations", |s| {
            open_eye(s);
            s.set_mode(Mode::Simulation);
        }))
        .child(rule_line())
        .child(item("Credits and licences", |s| {
            s.body.adding = false;
            if s.body.compare_mode {
                compare::toggle(&mut s.body);
            }
            s.body.resources = true;
            s.body.listing = false;
            s.body.phone = phone::Sheet::Library;
        }))
}

pub(super) fn other(w: f32, h: f32) -> El {
    el().absolute(0., 0.)
        .size(w, h)
        .child(
            el().absolute(0., 0.)
                .size(w, h)
                .on_press(|s: &mut AppState| s.body.other = false),
        )
        .child(
            col()
                .absolute(w - 316., 60.)
                .w(242.)
                .max_h(h - 72.)
                .padding(8.)
                .radius(16.)
                .fill(PANEL)
                .border(1., BORDER_HI)
                .shadow(8., 22., BG.alpha(0.55))
                .child(more().min_h(0.).scroll(ScrollSpec {
                    stick_bottom: false,
                })),
        )
}

pub(super) fn tools(s: &AppState, w: f32, h: f32) -> El {
    let b = &s.body;
    col()
        .absolute(w - 269., h - 302.)
        .w(248.)
        .gap(2.)
        .padding(8.)
        .radius(15.)
        .fill(PANEL)
        .border(1., BORDER_HI)
        .shadow(5., 15., BG.alpha(0.5))
        .child(item(
            if s.dissect {
                "Finish dissection"
            } else {
                "Dissect"
            },
            |s| {
                s.dissect = !s.dissect;
                s.body.left = true;
                s.body.compare_mode = false;
                s.body.compare = None;
            },
        ))
        .child(item("Recentre on the front view", |s| {
            let b = &mut s.body;
            let group = b.visible();
            if group.is_empty() {
                return;
            }
            b.focus(&group);
            b.half = (b.half * 0.73).max(0.01);
            b.angles = [0.; 2];
        }))
        .child(item("Structures in the scene", |s| {
            s.body.listing = true;
            s.body.resources = false;
        }))
        .child(item(
            if b.compare_mode {
                "Close comparison"
            } else {
                "Compare structures"
            },
            |s| compare::toggle(&mut s.body),
        ))
        .child(item("Report a bug or an error ↗", |_| {}).on_press(
            |s: &mut AppState, tx: &mut Tx| {
                s.body.tools = false;
                let _ = tx.open_url("https://github.com/llmsolver1/oculum/issues/new");
            },
        ))
}
