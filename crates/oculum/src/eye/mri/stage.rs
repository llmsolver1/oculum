use super::*;
use rune::{Drag, Phase, WheelEvent};

const DIRECTIONS: [&str; 3] = [
    "Temporal ←   anterior ↑   → nasal",
    "Temporal ←   superior ↑   → nasal",
    "Anterior ←   superior ↑   → posterior",
];

fn image(r: &Viewer, plane: usize, width: f32, height: f32) -> El {
    let [nx, ny, _] = r.volume.size(plane);
    let scale = (width / nx as f32).min(height / ny as f32);
    let (w, h) = (nx as f32 * scale, ny as f32 * scale);
    let mut image = el()
        .key(format!("mr-image-{plane}"))
        .size(w, h)
        .pixels(&r.images[plane])
        .label(format!(
            "{} slice {}. Drag to move the linked cursor.",
            PLANES[plane],
            r.slice(plane) + 1
        ))
        .on_wheel(move |s: &mut AppState, e: WheelEvent, tx: &mut Tx| {
            // A two-finger touch drag reports every few points: not a slice per event.
            if e.dy == 0. || e.touch {
                return false;
            }
            let r = edit(s);
            r.set_slice(plane, r.slice(plane) as f32 + e.dy.signum());
            tx.instant();
            true
        })
        .on_drag(move |s: &mut AppState, p: &mut Drag, tx: &mut Tx| {
            if p.phase == Phase::Up {
                return;
            }
            let r = edit(s);
            let [nx, ny, _] = r.volume.size(plane);
            let x = ((p.x / p.w * nx as f32) as usize).min(nx - 1);
            let y = ((p.y / p.h * ny as f32) as usize).min(ny - 1);
            let next = r.volume.point(plane, x, y, r.slice(plane));
            let old = r.cursor;
            r.cursor = next;
            for (view, [_, _, axis]) in AXES.into_iter().enumerate() {
                if next[axis] != old[axis] {
                    r.render(view);
                }
            }
            tx.instant();
        });
    if r.crosshair {
        let [a, b, _] = AXES[plane];
        let x = (nx as f32 - r.cursor[a] as f32 - 0.5) * scale;
        let y = (ny as f32 - r.cursor[b] as f32 - 0.5) * scale;
        // Keep the sampled voxel visible through the gap.
        let gap = (scale * 0.75).max(3.);
        for (left, top, lw, lh) in [
            (0., y - 0.5, x - gap, 1.),
            (x + gap, y - 0.5, w - x - gap, 1.),
            (x - 0.5, 0., 1., y - gap),
            (x - 0.5, y + gap, 1., h - y - gap),
        ] {
            if lw > 0. && lh > 0. {
                image = image.child(
                    el().absolute(left, top)
                        .size(lw, lh)
                        .fill(ACCENT.alpha(0.84)),
                );
            }
        }
    }
    el().size(width, height)
        .center()
        .fill(Color::srgb(0x030405))
        .radius(9.)
        .child(image)
}

fn views(r: &Viewer, w: f32, h: f32) -> El {
    let side = w >= 540. && w > h * 1.14;
    if (h < 260. && !side) || h < 160. {
        return image(r, r.plane, w, h);
    }
    let (tw, th, mw, mh) = if side {
        let tw = (w * 0.32).min(h * 0.56);
        (tw, (h - 6.) / 2., w - tw - 6., h)
    } else {
        let th = (h * 0.32).min(w * 0.49);
        ((w - 6.) / 2., th, w, h - th - 6.)
    };
    let mut others = if side { col() } else { row() }.gap(6.);
    for (plane, name) in PLANES.into_iter().enumerate() {
        if plane == r.plane {
            continue;
        }
        others = others.child(
            col()
                .size(tw, th)
                .child(
                    row()
                        .w_full()
                        .h(20.)
                        .center_y()
                        .justify_between()
                        .child(txt(name, 10., 600., PANEL_TEXT))
                        .child(txt(
                            format!("{} / {}", r.slice(plane) + 1, r.volume.size(plane)[2]),
                            9.,
                            550.,
                            MUTED,
                        )),
                )
                .child(image(r, plane, tw, th - 20.)),
        );
    }
    let layout = if side { row() } else { col() };
    layout
        .size(w, h)
        .gap(6.)
        .child(image(r, r.plane, mw, mh))
        .child(others)
}

pub(super) fn viewer(r: &Viewer, m: &Metrics) -> El {
    let w = m.center_w;
    let plane = r.plane;
    let n = r.volume.size(plane)[2];
    let slice = r.slice(plane);
    let (signal, id) = r.volume.sample(r.cursor);
    let group = if r.female { "Female" } else { "Male" };
    let mut tabs = row().w_full().center_y().gap(4.);
    for (i, name) in PLANES.into_iter().enumerate() {
        tabs = tabs.child(
            button(name, i == plane, move |s| edit(s).plane = i)
                .h(32.)
                .grow(1.),
        );
    }
    tabs = tabs.child(
        button("Labels", r.labels, |s| {
            let r = edit(s);
            r.labels = !r.labels;
            if r.labels && r.opacity == 0. {
                r.opacity = 0.53;
            }
            r.refresh();
        })
        .h(32.)
        .grow(1.),
    );
    let slider = row()
        .w_full()
        .center_y()
        .gap(6.)
        .child(
            button("−", false, |s| {
                let r = edit(s);
                r.set_slice(r.plane, r.slice(r.plane) as f32 - 1.);
            })
            .label("Previous slice")
            .size(34., 34.),
        )
        .child(stepped_slider(
            "mr-slice",
            "Slice · 1 mm",
            (slice + 1) as f32,
            1.,
            n as f32,
            format!("{} / {n}", slice + 1),
            w - 80.,
            1.,
            |s| {
                let r = super::viewer(s);
                (r.slice(r.plane) + 1) as f32
            },
            |s, x| {
                let r = edit(s);
                r.set_slice(r.plane, x - 1.);
            },
        ))
        .child(
            button("+", false, |s| {
                let r = edit(s);
                r.set_slice(r.plane, r.slice(r.plane) as f32 + 1.);
            })
            .label("Next slice")
            .size(34., 34.),
        );
    let mut readout = row()
        .w_full()
        .h(32.)
        .center_y()
        .gap(6.)
        .child(el().size(10., 10.).radius(5.).fill(if id == 0 {
            DIM
        } else {
            Color::srgb(TISSUES[id].1)
        }))
        .child(txt(TISSUES[id].0, 10.8, 650., TEXT))
        .child(txt(format!("T1 {signal}"), 9.5, 500., MUTED))
        .child(el().grow(1.))
        .child(button("Centre", false, |s| edit(s).centre()).h(31.));
    if m.w < 860. {
        readout = readout.child(button("Index", false, |s| s.phone_sheet = 2).h(31.));
    }
    let tall = m.main_h >= 450.;
    let h = m.main_h - if tall { 197. } else { 166. };
    let mut panel = col()
        .absolute(m.center_x, 5.)
        .w(w)
        .gap(5.)
        .child(
            row()
                .w_full()
                .h(16.)
                .center_y()
                .justify_between()
                .child(txt(format!("{group} · T1 average"), 10., 600., TEXT))
                .child(txt(
                    if r.labels && r.isolated != 0 {
                        format!("Only: {}", TISSUES[r.isolated].0)
                    } else {
                        "Right orbit".to_owned()
                    },
                    9.5,
                    600.,
                    GOLD,
                )),
        )
        .child(tabs)
        .child(
            row()
                .w_full()
                .h(16.)
                .center()
                .child(txt(DIRECTIONS[plane], 10., 550., MUTED)),
        )
        .child(views(r, w, h))
        .child(slider)
        .child(readout);
    if tall && m.w < 860. {
        panel = panel.child(
            row()
                .w_full()
                .gap(8.)
                .center_y()
                .child(flex_note(
                    "Drag on any image to move the linked cursor.",
                    MUTED,
                ))
                .child(button("Settings", false, |s| s.phone_sheet = 1).h(31.)),
        );
    } else if tall {
        let hint = "Drag on any image to inspect the same point in all views. Scroll to step through slices.";
        panel = panel.child(note(hint, MUTED));
    }
    el().w_full().h_full().fill(BG).child(panel)
}
