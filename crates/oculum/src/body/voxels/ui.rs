use super::*;
use crate::theme::*;
use rune::{Color, Drag, Phase, ScrollSpec, Tx, WheelEvent, col, el, row};

fn edit(s: &mut AppState) -> &mut Viewer {
    s.body.voxels.edit().expect("loaded voxel viewer")
}

impl Viewer {
    fn zoom(&mut self, amount: f32, at: [f32; 2]) {
        let next = (self.camera.zoom * amount).clamp(0.5, 6.);
        for (pan, p) in self.camera.pan.iter_mut().zip(at) {
            *pan = p + (*pan - p) * next / self.camera.zoom;
        }
        self.camera.zoom = next;
        self.hover = 0;
    }

    fn plane(&mut self, axis: usize) {
        self.cut = Some(axis);
        self.reverse = false;
        self.slice = self.shape()[axis] / 2;
        self.camera = Camera {
            angles: [[-1.28, 0.12], [0.2, 1.24], [0.2, 0.12]][axis],
            ..Default::default()
        };
        self.rebuild();
    }
}

fn stage(v: &Viewer, w: f32, h: f32) -> El {
    v.frame.borrow_mut().paint(v, w, h);
    el().key("vox-volume")
        .size(w, h)
        .pixels(&v.image)
        .on_pointer_move_local(|s: &mut AppState, p, tx| {
            if !p.pressing {
                let v = edit(s);
                let id = v.hit(p.x / p.w, p.y / p.h).map_or(0, |b| b.part);
                if id != v.hover {
                    v.hover = id;
                    tx.instant();
                }
            }
        })
        .on_hover_change(|s: &mut AppState, inside, _| {
            if !inside && let Some(v) = s.body.voxels.edit() {
                v.hover = 0
            }
        })
        .on_wheel(move |s: &mut AppState, e: WheelEvent, tx: &mut Tx| {
            let v = edit(s);
            if e.touch {
                // Two-finger touch drag pans, matching Shift-drag.
                v.camera.pan = [v.camera.pan[0] + e.dx / w, v.camera.pan[1] + e.dy / h];
                v.hover = 0;
            } else {
                let d = e.ticks.filter(|d| d.abs() > 0.001).unwrap_or(e.dy * 0.012);
                v.zoom((0.15 * d).exp(), [e.x / w - 0.5, e.y / h - 0.5]);
            }
            tx.instant();
            true
        })
        .on_magnify(
            move |s: &mut AppState, e: rune::MagnifyEvent, tx: &mut Tx| {
                edit(s).zoom(1. + e.delta, [e.x / w - 0.5, e.y / h - 0.5]);
                tx.instant();
                true
            },
        )
        .on_drag(|s: &mut AppState, d: &mut Drag, tx: &mut Tx| {
            let v = edit(s);
            match d.phase {
                Phase::Down => {
                    v.start = v.camera;
                    d.data = 0.;
                }
                Phase::Move => {
                    if d.dx.abs() + d.dy.abs() > 3. {
                        d.data = 1.;
                        v.hover = 0;
                        if v.tool == Tool::Pan || d.press_mods().shift {
                            v.camera.pan =
                                [v.start.pan[0] + d.dx / d.w, v.start.pan[1] + d.dy / d.h];
                        } else {
                            v.camera.angles = [
                                v.start.angles[0] + d.dx * 0.009,
                                (v.start.angles[1] + d.dy * 0.009).clamp(-1.57, 1.57),
                            ];
                        }
                    }
                }
                Phase::Up => {
                    if !d.cancelled() && d.data == 0. {
                        let hit = v.hit(d.x / d.w, d.y / d.h);
                        if v.tool == Tool::Dig {
                            if let Some(b) = hit {
                                v.holes.push((b.pos, v.brush));
                                v.rebuild();
                            }
                        } else {
                            v.selected = hit.map_or(0, |b| b.part);
                            v.hover = 0;
                        }
                    }
                }
            }
            tx.instant();
        })
}

fn models(model: usize) -> El {
    let mut models = row().gap(5.).flex_wrap();
    for (i, (name, _)) in MODELS.iter().enumerate() {
        models = models.child(button(*name, i == model, move |s| {
            if i == model {
                if let Some(v) = s.body.voxels.edit() {
                    v.restore();
                }
            } else {
                s.body.voxels.load(i);
            }
        }));
    }
    models
}

fn panel(v: &Viewer, w: f32, h: f32) -> El {
    let mut tools = row().gap(5.).flex_wrap();
    for (t, title) in [
        (Tool::Explore, "Inspect"),
        (Tool::Dig, "Dig"),
        (Tool::Cut, "Cut"),
        (Tool::Pan, "Pan"),
    ] {
        tools = tools.child(pill(title, t == v.tool, move |s| {
            let v = edit(s);
            v.tool = t;
            if t == Tool::Cut && v.cut.is_none() {
                v.plane(2);
            }
        }));
    }
    let mut panel = col()
        .size(w, h)
        .fill(PANEL)
        .padding(14.)
        .gap(10.)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(eyebrow("VOXEL EXPLORER"))
        .child(models(v.model))
        .child(rule_line())
        .child(tools);
    if v.selected != 0 && v.tool == Tool::Explore {
        let layer = group(v.model, v.selected);
        panel = panel
            .child(para(
                &catalog().parts[v.selected as usize - 1].name,
                12.,
                GOLD,
            ))
            .child(
                row()
                    .gap(5.)
                    .flex_wrap()
                    .child(button("Peel layer", false, move |s| {
                        let v = edit(s);
                        v.enabled &= !(1 << layer);
                        v.rebuild();
                    }))
                    .child(button("Isolate layer", false, move |s| {
                        let v = edit(s);
                        v.enabled = 1 << layer;
                        v.rebuild();
                    })),
            );
    }
    if v.tool == Tool::Dig {
        let mut brushes = row().gap(5.).flex_wrap();
        for (r, label) in [(1, "Fine"), (4, "Medium"), (9, "Large")] {
            brushes = brushes.child(button(label, v.brush == r, move |s| edit(s).brush = r));
        }
        panel = panel.child(brushes).child(para(
            "Tap a block to excavate. Drag to turn the model.",
            11.,
            MUTED,
        ));
    }
    if !v.holes.is_empty() {
        panel = panel.child(
            row()
                .gap(5.)
                .child(button(
                    format!("Undo dig · {}", v.holes.len()),
                    false,
                    |s| {
                        let v = edit(s);
                        v.holes.pop();
                        v.rebuild();
                    },
                ))
                .child(button("Refill", false, |s| {
                    let v = edit(s);
                    v.holes.clear();
                    v.rebuild();
                })),
        );
    }
    if v.tool == Tool::Cut || v.cut.is_some() {
        let mut axes = row().gap(5.).flex_wrap();
        for (axis, name) in [(0, "Sagittal"), (2, "Frontal"), (1, "Axial")] {
            axes = axes.child(button(name, v.cut == Some(axis), move |s| {
                edit(s).plane(axis)
            }));
        }
        panel = panel.child(axes);
    }
    if let Some(axis) = v.cut {
        let n = v.shape()[axis];
        panel = panel
            .child(stepped_slider(
                "voxel-plane",
                "Slice",
                v.slice as f32,
                0.,
                (n - 1) as f32,
                format!("{} / {}", v.slice + 1, n),
                w - 32.,
                1.,
                |s| {
                    s.body
                        .voxels
                        .viewer
                        .get()
                        .and_then(Option::as_ref)
                        .map_or(0., |v| v.slice as f32)
                },
                |s, x| {
                    let v = edit(s);
                    let slice = x.round() as usize;
                    if slice != v.slice {
                        v.slice = slice;
                        v.rebuild();
                    }
                },
            ))
            .child(
                row()
                    .gap(5.)
                    .child(button("Reverse", v.reverse, |s| {
                        let v = edit(s);
                        v.reverse = !v.reverse;
                        if v.cut == Some(1) {
                            v.camera.angles[1] *= -1.;
                        } else {
                            v.camera.angles[0] += std::f32::consts::PI;
                        }
                        v.rebuild();
                    }))
                    .child(button("Clear cut", false, |s| {
                        let v = edit(s);
                        v.cut = None;
                        v.camera = Camera::default();
                        v.rebuild();
                    })),
            );
    }
    panel = panel.child(rule_line()).child(eyebrow("LAYERS")).child(
        row()
            .gap(5.)
            .flex_wrap()
            .child(button("Show all", false, |s| {
                let v = edit(s);
                v.enabled = v.available;
                v.rebuild();
            }))
            .child(button("Hide all", false, |s| {
                let v = edit(s);
                v.enabled = 0;
                v.rebuild();
            }))
            .child(button("Restore", false, |s| edit(s).restore())),
    );
    let mut layers = row().gap(6.).flex_wrap();
    for (i, &(name, color)) in GROUPS.iter().enumerate() {
        let bit = 1 << i;
        if v.available & bit == 0 {
            continue;
        }
        let enabled = v.enabled & bit != 0;
        layers = layers.child(
            row()
                .center_y()
                .gap(4.)
                .child(el().size(8., 8.).radius(2.).fill(if enabled {
                    Color::srgb(color)
                } else {
                    BORDER_HI
                }))
                .child(button(name, enabled, move |s| {
                    let v = edit(s);
                    v.enabled ^= bit;
                    v.rebuild();
                })),
        );
    }
    panel.child(layers).child(rule_line()).child(para(
        "Blocks made from the meshes · Z-Anatomy, BodyParts3D, A. Winkler, CAHID · CC BY-SA 4.0",
        10.,
        MUTED,
    ))
}

pub(in crate::body) fn view(s: &AppState, cx: &mut Cx<AppState>, w: f32, h: f32) -> El {
    let explorer = &s.body.voxels;
    let index = explorer.model;
    let model = MODELS[index].0;
    let exit = button("← Explore", false, |s| s.body.voxels = Default::default());
    let Some(Some(v)) = explorer.viewer.get() else {
        let mut status = col()
            .size(w, h)
            .fill(STAGE)
            .padding(14.)
            .gap(12.)
            .child(exit);
        if explorer.viewer.get().is_none() {
            cx.wake_at_unix(cx.unix_ms() + 100);
            status = status.child(txt(format!("Loading {model}…"), 13., 600., TEXT));
        } else {
            status = status
                .child(txt(format!("Could not load {model}."), 13., 600., TEXT))
                .child(button("Retry", true, move |s| s.body.voxels.load(index)));
        }
        return status.child(models(index));
    };
    let narrow = w < 680.;
    let pw = if narrow { w } else { 264. };
    let ph = if narrow { (h * 0.4).min(300.) } else { h };
    let sw = if narrow { w } else { w - pw };
    let sh = if narrow { h - ph } else { h };
    let id = if v.hover != 0 { v.hover } else { v.selected };
    let caption = if id != 0 {
        catalog().parts[id as usize - 1].name.clone()
    } else if v.surface.is_empty() {
        "No blocks visible · restore layers or adjust cut".into()
    } else {
        match v.tool {
            Tool::Pan => "Drag to pan · scroll to zoom",
            Tool::Dig => "Tap to dig · drag to rotate",
            _ => "Tap to identify · drag to rotate · scroll to zoom",
        }
        .into()
    };
    let top = row()
        .w_full()
        .h(42.)
        .px(10.)
        .center_y()
        .justify_between()
        .child(exit)
        .child(txt(format!("{model} · {} mm", v.data[3]), 11., 650., TEXT))
        .child(
            row()
                .gap(4.)
                .child(button("−", false, |s| edit(s).zoom(0.8, [0.; 2])))
                .child(button("Fit", false, |s| edit(s).camera = Camera::default()))
                .child(button("+", false, |s| edit(s).zoom(1.25, [0.; 2]))),
        );
    let body = col()
        .size(sw, sh)
        .fill(STAGE)
        .child(top)
        .child(stage(v, sw, (sh - 88.).max(1.)))
        .child(el().w_full().h(46.).px(12.).center().child(para(
            caption,
            11.5,
            if id != 0 { GOLD } else { MUTED },
        )));
    let root = if narrow { col() } else { row() };
    root.size(w, h).fill(BG).child(body).child(panel(v, pw, ph))
}
