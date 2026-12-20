use super::*;

// Keep a stable Pixels handle per plane. A drag can deliver many events between
// frames; only upload the final visible slice, and leave the scout alone.
pub(super) struct Slice {
    pixels: Pixels,
    rendered: Cell<Option<(&'static str, usize, i32, i32)>>,
}

impl Default for Slice {
    fn default() -> Self {
        Self {
            pixels: Pixels::new(),
            rendered: Cell::new(None),
        }
    }
}

const DIRECTIONS: [[&str; 4]; 3] = [
    ["R", "L", "A", "P"],
    ["R", "L", "S", "I"],
    ["A", "P", "S", "I"],
];

impl Volumes {
    fn image(&self, data: &[u8], plane: usize, w: f32, h: f32) -> (El, f32, f32) {
        let [a, b, c] = AXES[plane];
        let size = self.study.size;
        let (nx, ny) = (size[a], size[b]);
        let slice = &self.images[plane];
        let key = (self.study.file, self.cursor[c], self.width, self.level);
        if slice.rendered.get() != Some(key) {
            let lut: [[u8; 4]; 256] = std::array::from_fn(|i| {
                let g = (128 + (hu(i as u8) - self.level) * 255 / self.width).clamp(0, 255) as u8;
                [g, g, g, 255]
            });
            let mut p = self.cursor;
            let mut rgba = Vec::with_capacity(nx * ny * 4);
            for y in 0..ny {
                p[b] = y;
                for x in 0..nx {
                    p[a] = x;
                    rgba.extend_from_slice(&lut[voxel(data, size, p) as usize]);
                }
            }
            slice.pixels.set(nx as u32, ny as u32, rgba);
            slice.rendered.set(Some(key));
        }
        let scale = (w / nx as f32).min(h / ny as f32);
        let (iw, ih) = (nx as f32 * scale, ny as f32 * scale);
        (
            el().absolute((w - iw) / 2., (h - ih) / 2.)
                .size(iw, ih)
                .pixels(&slice.pixels),
            iw,
            ih,
        )
    }

    fn scout(&self, data: &[u8], side: f32) -> El {
        let plane = if self.plane == 0 { 1 } else { 0 };
        let (image, w, h) = self.image(data, plane, side, side);
        let axis = self.axis();
        let pos = (self.cursor[axis] as f32 + 0.5) / self.study.size[axis] as f32;
        let horizontal = axis == AXES[plane][1];
        let (x, y, lw, lh) = if horizontal {
            (0., h * pos, w, 1.5)
        } else {
            (w * pos, 0., 1.5, h)
        };
        el().size(side, side)
            .fill(Color::srgb(0))
            .radius(9.)
            .border(1., PANEL_HEAD)
            .child(
                image
                    .child(el().absolute(x, y).size(lw, lh).fill(GOLD))
                    .on_drag(move |s: &mut AppState, d: &mut Drag, tx: &mut Tx| {
                        if d.phase == Phase::Up {
                            return;
                        }
                        let v = &mut s.body.volumes;
                        let ratio = if horizontal { d.y / d.h } else { d.x / d.w };
                        v.slice(ratio * v.study.size[axis] as f32 - 0.5);
                        tx.instant();
                    }),
            )
    }

    pub(super) fn panel(&self, w: f32, h: f32) -> El {
        let mut panel = el().size(w, h).min_h(h).fill(Color::srgb(0)).radius(18.);
        let Some(data) = self.data() else {
            let study = self.study;
            let mut status = col().size(w, h).center().gap(10.);
            if self.download.as_ref().and_then(|d| d.get()).is_none() {
                status = status.child(txt(format!("Loading {}…", study.title), 13., 600., TEXT));
            } else {
                status = status
                    .child(txt("Could not load this study.", 13., 600., TEXT))
                    .child(button("Retry", true, move |s| s.body.volumes.select(study)));
                if study.file != STUDIES[0].file {
                    status = status.child(button("Open abdomen CT", false, |s| {
                        s.body.volumes.select(&STUDIES[0])
                    }));
                }
            }
            return panel.child(status);
        };
        let [a, b, c] = AXES[self.plane];
        let (mut image, iw, ih) = self.image(data, self.plane, w, h);
        let size = self.study.size;
        let dot = |p: [usize; 3], color: Color, r: f32| {
            let x = (p[a] as f32 + 0.5) * iw / size[a] as f32;
            let y = (p[b] as f32 + 0.5) * ih / size[b] as f32;
            el().absolute(x - r, y - r)
                .size(2. * r, 2. * r)
                .radius(r)
                .border(2., color)
        };
        if self.colours {
            for (i, &(_, point)) in self.study.points.iter().enumerate() {
                if point[c] == self.cursor[c] {
                    let colour = self.colour(i);
                    image = image.child(dot(point, colour, 6.).fill(colour.alpha(0.5)));
                }
            }
        }
        if self.marker {
            image = image.child(dot(self.cursor, GOLD, 9.));
        }
        panel = panel
            .on_wheel(|s: &mut AppState, e: WheelEvent, tx: &mut Tx| {
                // A two-finger touch drag reports every few points: not a slice per event.
                if e.touch {
                    return false;
                }
                if e.dy != 0. {
                    s.body.volumes.step(e.dy.signum() as i32);
                    tx.instant();
                }
                true
            })
            .child(
                image.on_drag(move |s: &mut AppState, d: &mut Drag, tx: &mut Tx| {
                    if d.phase == Phase::Up {
                        return;
                    }
                    let v = &mut s.body.volumes;
                    let mut p = v.cursor;
                    for (axis, ratio) in [(a, d.x / d.w), (b, d.y / d.h)] {
                        p[axis] = ((ratio * size[axis] as f32) as usize).min(size[axis] - 1);
                    }
                    v.locate(p);
                    tx.instant();
                }),
            );
        let positions = [
            (8., h / 2. - 10.),
            (w - 28., h / 2. - 10.),
            (w / 2. - 10., 7.),
            (w / 2. - 10., h - 27.),
        ];
        for (label, (x, y)) in DIRECTIONS[self.plane].into_iter().zip(positions) {
            panel = panel.child(el().absolute(x, y).size(20., 20.).center().child(txt(
                label,
                10.5,
                700.,
                Color::srgb(0xc6ad70),
            )));
        }
        if self.marker || self.detailed {
            let name = self
                .study
                .points
                .iter()
                .find(|p| p.1 == self.cursor)
                .map_or("", |p| p.0);
            let value = hu(voxel(data, size, self.cursor));
            panel = panel.child(
                txt(format!("{name}  ≈ {value} HU"), 10., 550., TEXT)
                    .absolute(12., if w < 510. { 30. } else { 10. })
                    .fill(alpha(BG, 0.84))
                    .radius(6.)
                    .padding(5.),
            );
        }
        let side = (h * 0.18).min(w * 0.16).clamp(42., 84.);
        if h >= 180. {
            panel = panel.child(self.scout(data, side).absolute(12., h - side - 12.));
        }
        let mut expand = el()
            .absolute(w - 52., h - 52.)
            .size(44., 44.)
            .radius(9.)
            .fill(INSET)
            .border(1., BORDER)
            .hover_fill(CARD)
            .role("button")
            .focusable(true)
            .label(if self.fullscreen {
                "Exit full screen"
            } else {
                "Full screen"
            })
            .on_press(|s: &mut AppState| {
                let v = &mut s.body.volumes;
                v.fullscreen = !v.fullscreen;
            });
        for (x, y) in [(14., 14.), (23., 14.), (14., 23.), (23., 23.)] {
            let left = (x == 14.) != self.fullscreen;
            let top = (y == 14.) != self.fullscreen;
            expand = expand.child(el().absolute(x, y).size(7., 7.).border_sides(
                [
                    if top { 1.5 } else { 0. },
                    if left { 0. } else { 1.5 },
                    if top { 0. } else { 1.5 },
                    if left { 1.5 } else { 0. },
                ],
                TEXT,
            ));
        }
        panel.child(expand)
    }

    pub(super) fn scrubber(&self, w: f32) -> El {
        let axis = self.axis();
        let n = self.cursor[axis];
        let max = self.study.size[axis] - 1;
        let label = if w >= 470. {
            format!("{} · {} / {}", PLANES[self.plane], n + 1, max + 1)
        } else {
            format!("{} / {}", n + 1, max + 1)
        };
        let readout = if w >= 470. { 124. } else { 68. };
        let width = (w - 92. - readout).max(16.);
        let x = (width - 14.) * n as f32 / max as f32;
        let arrow = |glyph: &'static str, delta: i32| {
            el().size(34., 30.)
                .radius(15.)
                .fill(PANEL)
                .border(1., BORDER)
                .hover_fill(CARD_HI)
                .role("button")
                .label(if delta < 0 {
                    "Previous slice"
                } else {
                    "Next slice"
                })
                .focusable(true)
                .center()
                .child(txt(glyph, 18., 500., TEXT))
                .on_press(move |s: &mut AppState| s.body.volumes.step(delta))
        };
        let rail = el()
            .key("ct-slice")
            .size(width, 34.)
            .role("slider")
            .label("Slice")
            .focusable(true)
            .range_value((n + 1) as f64, 1., (max + 1) as f64)
            .range_step(1.)
            .on_step(|s: &mut AppState, steps: i32, tx| {
                s.body.volumes.step(steps);
                tx.instant();
            })
            .on_set_value(|s: &mut AppState, value: f64, _| s.body.volumes.slice(value as f32 - 1.))
            .on_drag(move |s: &mut AppState, d: &mut Drag, tx: &mut Tx| {
                if d.phase != Phase::Up {
                    s.body
                        .volumes
                        .slice((d.x - 7.) / (width - 14.) * max as f32);
                    tx.instant();
                }
            })
            .child(
                el().absolute(0., 15.)
                    .size(width, 4.)
                    .radius(2.)
                    .fill(BORDER_HI),
            )
            .child(
                el().absolute(0., 15.)
                    .size(x + 7., 4.)
                    .radius(2.)
                    .fill(GOLD),
            )
            .child(el().absolute(x, 10.).size(14., 14.).radius(7.).fill(GOLD));
        row()
            .w(w)
            .h(36.)
            .min_h(36.)
            .center_y()
            .gap(8.)
            .child(arrow("‹", -1))
            .child(rail)
            .child(arrow("›", 1))
            .child(el().w(readout).center().child(txt(label, 10., 550., MUTED)))
    }
}
