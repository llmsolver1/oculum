use super::*;
use std::f32::consts::FRAC_PI_2;

#[derive(Default)]
pub(super) struct State {
    // World coordinates in mm, so reframing doesn't move a remembered section.
    levels: [Option<f32>; 3],
    camera: Option<[f32; 5]>,
}

fn axis(b: &Body) -> usize {
    b.plane.unsigned_abs() as usize - 1
}

fn origin(b: &Body) -> f32 {
    b.pivot[axis(b)] * 1000.
}

/// Offset in millimetres from the same pivot used in the GPU clipping plane.
fn limits(b: &Body) -> (f32, f32) {
    let k = axis(b);
    let mut lo = f32::INFINITY;
    let mut hi = f32::NEG_INFINITY;
    for i in b.visible() {
        let p = &catalog().parts[i];
        lo = lo.min(p.bounds[0][k]);
        hi = hi.max(p.bounds[1][k]);
    }
    if hi <= lo {
        return (-1., 1.);
    }
    (
        (lo * 1000. - origin(b)).floor(),
        (hi * 1000. - origin(b)).ceil(),
    )
}

pub(super) fn set(b: &mut Body, plane: i32) {
    b.question = None;
    b.tools = false;
    if plane != 0 && b.compare_mode {
        compare::toggle(b);
    }
    if b.plane.abs() == plane {
        return;
    }
    if b.plane != 0 {
        b.slice.levels[axis(b)] = Some(origin(b) + b.cut);
    } else {
        b.slice.camera = Some([b.half, b.angles[0], b.angles[1], b.pan[0], b.pan[1]]);
    }
    b.fly(0.);
    b.plane = if plane == 1 { -1 } else { plane };
    if plane == 0 {
        if let Some([half, yaw, pitch, x, y]) = b.slice.camera.take() {
            b.half = half;
            b.angles = [yaw, pitch];
            b.pan = [x, y];
        }
        b.cut = 0.;
        return;
    }
    let whole = b.region == 0 && b.only.is_none() && !b.orbit;
    let (lo, hi) = limits(b);
    let k = axis(b);
    let default = if whole {
        // The coronal ruler is relative to the centre of the depth extent,
        // not the arbitrary origin of the imported geometry.
        [0., 1120., origin(b) + (lo + hi) * 0.5 - 25.][k]
    } else {
        origin(b)
    };
    let cut = b.slice.levels[k].unwrap_or(default) - origin(b);
    b.cut = if (lo..=hi).contains(&cut) {
        cut
    } else {
        (lo + hi) / 2.
    };
    if let Some([half, _, _, x, y]) = b.slice.camera {
        b.half = if whole && plane == 2 {
            half.min(0.76)
        } else {
            half
        };
        b.pan = [x, y];
    }
    b.angles = match plane {
        2 => [-0.70, 1.09],
        1 => [-FRAC_PI_2, 0.],
        _ => [0., 0.],
    };
}

pub(super) fn flip(b: &mut Body) {
    b.plane *= -1;
    b.tools = false;
}

const STEP: f32 = 3.;

pub(super) fn step(b: &mut Body, mm: f32) {
    let (lo, hi) = limits(b);
    b.cut = (b.cut + mm).clamp(lo, hi);
}

fn label(b: &Body) -> String {
    let mm = if b.plane.abs() == 3 && b.region == 0 && b.only.is_none() && !b.orbit {
        let (lo, hi) = limits(b);
        b.cut - (lo + hi) * 0.5
    } else {
        origin(b) + b.cut
    };
    if b.plane.abs() == 2 {
        return format!("{:.1} cm from the floor", mm / 10.);
    }
    let side = match (b.plane.abs(), mm > 0.) {
        (1, _) if mm.abs() < 0.05 => return "midline".into(),
        (1, true) => "left",
        (1, false) => "right",
        (_, true) => "anterior",
        (_, false) => "posterior",
    };
    let distance = (mm.abs() * 10.).round() / 10.;
    format!("{distance} mm {side}")
}

fn selector(b: &Body) -> El {
    let mut bar = row()
        .label("Slice plane")
        .gap(CONTROL_GAP)
        .size(212.+2.*CONTROL_GAP, 43.)
        .center()
        .radius(22.)
        .fill(PANEL_HEAD)
        .border(1., BORDER);
    for (i, title, width) in [(2, "Axial", 55.), (3, "Coronal", 75.), (1, "Sagittal", 70.)] {
        let active = b.plane.abs() == i;
        bar = bar.child(
            el().role("button")
                .focusable(true)
                .label(title)
                .size(width, 43.)
                .center()
                .on_press(move |s: &mut AppState, tx: &mut Tx| {
                    set(&mut s.body, i);
                    tx.instant();
                })
                .child(
                    el().size(width, 31.)
                        .radius(16.)
                        .center()
                        .fill(if active {
                            Color::srgb(0xcdb993)
                        } else {
                            Color::TRANSPARENT
                        })
                        .child(txt(title, 10.8, 600., if active { BG } else { MUTED })),
                ),
        );
    }
    bar
}

pub(super) fn controls(b: &Body, w: f32, h: f32, right: f32) -> El {
    let phone = w < 860.;
    let mut root = el()
        .key("slice-controls")
        .absolute(0., 0.)
        .size(w, h)
        .child(
            row()
                .absolute(0., if phone { 104. } else { 100. })
                .w(w)
                .justify_center()
                .child(selector(b)),
        );
    if !phone && b.tools {
        root = root
            .child(chip("Flip slice", false, |s| flip(&mut s.body)).absolute(w - 177., h - 344.));
    }
    let (width, height, margin, pad, thumb, track, button) = if phone {
        (56., h - 224., 6., 55., 42., 8., 44.)
    } else {
        (58., (h - 260.).clamp(196., 560.), 22., 76., 32., 6., 40.)
    };
    if height < 140. {
        return root;
    }
    let x = w - right - margin - width;
    let y = if phone { 106. } else { (h - height) / 2. };
    let length = height - 2. * pad;
    let (lo, hi) = limits(b);
    let cut = b.cut.clamp(lo, hi);
    let offset = (hi - cut) / (hi - lo) * length;
    let gold = Color::srgb(0xe5cc92);
    let mut rail = el()
        .key("slice-level-rail")
        .absolute(x, y)
        .size(width, height)
        .radius(width / 2.)
        .fill(PANEL_HEAD.alpha(0.95))
        .border(1., BORDER);
    if !phone {
        let (top, bottom) = match b.plane.abs() {
            1 => ("LEFT", "RIGHT"),
            2 => ("TOP", "BOTTOM"),
            _ => ("FRONT", "BACK"),
        };
        for (text, pos) in [(top, 56.), (bottom, height - 70.)] {
            rail = rail.child(
                txt(text, 8.5, 650., DIM)
                    .absolute(0., pos)
                    .w(width)
                    .align(rune::Align::Center),
            );
        }
    }
    for (name, up, mm) in [("Next slice", true, STEP), ("Previous slice", false, -STEP)] {
        let inset = (width - button) / 2.;
        rail = rail.child(
            el().absolute(inset, if up { inset } else { height - inset - button })
                .size(button, button)
                .radius(button / 2.)
                .center()
                .role("button")
                .focusable(true)
                .label(name)
                .fill(CARD)
                .hover_fill(CARD_HI)
                .child(phone::chevron(up))
                .on_press(move |s: &mut AppState, tx: &mut Tx| {
                    step(&mut s.body, mm);
                    tx.instant();
                }),
        );
    }
    for i in 0..=10 {
        for dx in [-11., 6.] {
            rail = rail.child(
                el().absolute(width / 2. + dx, pad + length * i as f32 / 10.)
                    .size(5., 1.)
                    .fill(BORDER_HI),
            );
        }
    }
    let track_x = (width - track) / 2.;
    rail = rail
        .child(
            el().absolute(track_x, pad)
                .size(track, length)
                .radius(4.)
                .fill(BORDER),
        )
        .child(
            el().absolute(track_x, pad + offset)
                .size(track, length - offset)
                .radius(4.)
                .fill(gold.alpha(0.4)),
        )
        .child(
            el().absolute((width - thumb) / 2., pad + offset - thumb / 2.)
                .size(thumb, thumb)
                .radius(thumb / 2.)
                .fill(BG)
                .border(1., gold.alpha(0.65))
                .center()
                .child(
                    el().size(thumb - 8., thumb - 8.)
                        .radius(thumb / 2.)
                        .fill(gold),
                ),
        )
        .child(
            el().absolute(0., pad - thumb / 2.)
                .size(width, length + thumb)
                .role("slider")
                .label("Slice level")
                .focusable(true)
                .range_value(cut as f64, lo as f64, hi as f64)
                .range_step(STEP as f64)
                .on_step(|s: &mut AppState, n, _| step(&mut s.body, n as f32 * STEP))
                .on_drag(move |s: &mut AppState, d: &mut Drag, tx: &mut Tx| {
                    if matches!(d.phase, Phase::Down) {
                        d.data = s.body.cut;
                    }
                    let value = if d.press_mods().shift {
                        d.data - d.dy * 0.1
                    } else {
                        hi - (d.y - thumb / 2.) / length * (hi - lo)
                    };
                    s.body.cut = if d.cancelled() {
                        d.data
                    } else {
                        ((value * 10.).round() / 10.).clamp(lo, hi)
                    };
                    s.body.dragging = !d.cancelled() && !matches!(d.phase, Phase::Up);
                    tx.instant();
                }),
        );
    root.child(rail).child(
        row()
            .absolute(x - 180., y + pad + offset - 15.)
            .w(180.)
            .justify_end()
            .child(
                el().h(30.)
                    .px(10.)
                    .center()
                    .radius(8.)
                    .fill(PANEL_HEAD)
                    .border(1., gold.alpha(0.4))
                    .child(txt(label(b), 10.4, 650., TEXT)),
            ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_sections_and_camera() {
        let mut s = AppState::new();
        show_body(&mut s);
        let b = &mut s.body;
        b.angles = [0.2, -0.3];
        b.pan = [0.1, 0.05];
        let camera = b.pose();
        set(b, 2);
        assert_eq!(label(b), "112.0 cm from the floor");
        assert_eq!(b.angles, [-0.70, 1.09]);
        assert_eq!(b.half, 0.76);
        let mut rt = rune::Runtime::new(
            s,
            |s, _| controls(&s.body, 1920., 889., 0.),
            (1920., 889.),
            rune::Env::new(true, 1.),
        );
        rt.frame(1. / 60.);
        assert!(rt.overflow_warnings().is_empty());
        let elements = rt.elements();
        for name in [
            "Axial",
            "Coronal",
            "Sagittal",
            "Next slice",
            "Previous slice",
            "Slice level",
        ] {
            assert!(
                elements
                    .iter()
                    .any(|e| e.label.as_deref() == Some(name) && e.visible[3] > 0.),
                "{name}"
            );
        }
        let b = &mut rt.state.body;
        set(b, 3);
        assert_eq!(label(b), "25 mm posterior");
        assert_eq!(b.angles, [0., 0.]);
        step(b, 3.);
        set(b, 1);
        assert_eq!(b.plane, -1);
        assert_eq!(b.angles, [-FRAC_PI_2, 0.]);
        assert_eq!(label(b), "midline");
        step(b, 3.);
        assert_eq!(label(b), "3 mm left");
        step(b, -6.);
        assert_eq!(label(b), "3 mm right");
        set(b, 3);
        assert_eq!(label(b), "22 mm posterior");
        set(b, 0);
        assert_eq!(b.pose(), camera);
    }
}
