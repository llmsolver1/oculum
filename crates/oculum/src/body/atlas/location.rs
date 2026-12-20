//! An orientation strip independent of the microscope camera. The expanded
//! map remains visible during orbit and uses the same quadrant as the scene.
use super::super::zoom::location::{Field, Site};
use super::*;
use rune::{LineCap, Shape};

const GOLD: u32 = 0xffd489;
const MINT: u32 = 0x70dbcc;
const DARK: u32 = 0x15151b;

struct Drawing(Shape);
impl Drawing {
    fn take(&mut self) -> Shape {
        std::mem::replace(&mut self.0, Shape::new())
    }
    fn line(&mut self, a: [f32; 2], b: [f32; 2], width: f32, colour: u32) {
        self.0 = self
            .take()
            .line(a, b, width, LineCap::Round, Color::srgb(colour));
    }
    fn dot(&mut self, x: f32, y: f32, r: f32, c: u32) {
        let circle = (0..36)
            .map(|i| {
                let a = std::f32::consts::TAU * i as f32 / 36.;
                [x + r * a.cos(), y + r * a.sin()]
            })
            .collect::<Vec<_>>();
        self.0 = self.take().fill(circle, Color::srgb(c));
    }
    fn spot(&mut self, x: f32, y: f32) {
        self.dot(x, y, 6., DARK);
        self.dot(x, y, 4.6, GOLD);
        self.dot(x, y, 2.1, 0x732f18);
    }
    fn chevron(&mut self, x: f32) {
        self.line([x - 3., 31.], [x + 2., 36.], 2., 0xa6a7ac);
        self.line([x + 2., 36.], [x - 3., 41.], 2., 0xa6a7ac);
    }
    fn head(&mut self, site: Site) {
        // Frontal orientation: the subject's right eye is on the left.
        self.line([35., 43.], [35., 56.], 16., 0xa47661);
        self.line([17., 61.], [28., 57.], 11., 0xa47661);
        self.line([28., 57.], [42., 57.], 11., 0xa47661);
        self.line([42., 57.], [53., 61.], 11., 0xa47661);
        self.dot(35., 27., 20., 0xe3b38f);
        self.dot(35., 34., 16., 0xe3b38f);
        self.dot(28., 28., 3., DARK);
        self.dot(42., 28., 3., DARK);
        self.line([32., 41.], [38., 41.], 1.6, 0x985a4d);
        match site {
            Site::LeftFundus => self.spot(42., 28.),
            Site::Cortex | Site::Chiasm | Site::Pathway => self.spot(35., 15.),
            _ => self.spot(28., 28.),
        }
    }
    fn globe(&mut self, x: f32, site: Site, field: Field) {
        self.line([x + 20., 41.], [x + 36., 47.], 8., 0xbe8d67);
        self.dot(x, 36., 28., 0xe7d2b9);
        self.dot(x, 36., 24., 0xc86747);
        self.dot(x, 36., 21., 0x532c30);
        self.dot(x - 22., 36., 13., 0x738a98);
        self.dot(x - 20., 36., 9., 0x29414e);
        self.line([x - 15., 28.], [x - 15., 44.], 7., 0xb5e1e2);
        let sy = field.signs()[1];
        self.line(
            [x - 32., 36. - sy * 8.],
            [x - 15., 36. - sy * 4.],
            1.3,
            GOLD,
        );
        self.line(
            [x - 15., 36. - sy * 4.],
            [x + 21., 36. + sy * 6.],
            1.3,
            GOLD,
        );
        match site {
            Site::Nerve | Site::Chiasm | Site::Pathway | Site::Cortex => self.spot(x + 31., 45.),
            Site::Vitreous => self.spot(x + 6., 32.),
            Site::Globe => self.spot(x - 15., 36.),
            _ => self.spot(x + 21., 36. + sy * 6.),
        }
    }
    fn fundus(&mut self, x: f32, field: Field, site: Site, example: bool) {
        self.dot(x, 36., 28., 0x9b442e);
        self.dot(x, 36., 24., 0xb65a3b);
        let s = if site == Site::RightFundus { 1. } else { -1. };
        for side in [-1., 1.] {
            self.line(
                [x + s * 17., 36.],
                [x + s * 9., 36. + side * 14.],
                2.3,
                0x6a2220,
            );
            self.line(
                [x + s * 9., 36. + side * 14.],
                [x - s * 12., 36. + side * 16.],
                2.,
                0x6a2220,
            );
            self.line(
                [x + s * 3., 36. + side * 15.],
                [x - s * 4., 36. + side * 22.],
                1.4,
                0x6a2220,
            );
        }
        self.dot(x + s * 17., 36., 4., 0xffca8b);
        self.dot(x, 36., 4., 0x763328);
        if example {
            let [sx, sy] = field.signs();
            self.spot(x - sx * 8., 36. + sy * 8.);
        } else if matches!(
            site,
            Site::Nerve | Site::Pathway | Site::Chiasm | Site::Cortex
        ) {
            self.spot(x + s * 17., 36.);
        } else if site == Site::Macula {
            self.spot(x, 36.);
        }
    }
    fn layers(&mut self, x: f32, site: Site) {
        for (i, c) in [
            0xd39374, 0xba5955, 0xc89961, 0x9c6a93, 0x896059, 0x579f95, 0x794133,
        ]
        .into_iter()
        .enumerate()
        {
            let y = 14. + i as f32 * 7.5;
            self.line(
                [x - 22., y],
                [x + 22., y],
                5.8,
                if site.layer() == Some(i) { GOLD } else { c },
            );
        }
        if let Some(i) = site.layer() {
            self.spot(x, 14. + i as f32 * 7.5);
        }
    }
    fn chart(&mut self, x: f32, field: Field) {
        for n in -2..=2 {
            let d = n as f32 * 12.;
            self.line([x - 24., 36. + d], [x + 24., 36. + d], 1.4, 0x8c939b);
            self.line([x + d, 12.], [x + d, 60.], 1.4, 0x8c939b);
        }
        self.dot(x, 36., 2.8, MINT);
        let [sx, sy] = field.signs();
        self.spot(x + sx * 12., 36. - sy * 12.);
    }
}

fn diagram(z: &zoom::Ladder, site: Site, large: bool, side: f32) -> El {
    let example = z.chain().key == "scotoma";
    let width = if large { 344. } else { 158. };
    let mut d = Drawing(Shape::new().view_box(width, 72.));
    if large {
        d.head(site);
        d.chevron(76.);
        d.globe(116., site, z.field);
        d.chevron(163.);
        d.fundus(205., z.field, site, example);
        d.chevron(247.);
        if example {
            d.chart(294., z.field);
        } else {
            d.layers(294., site);
        }
    } else {
        d.globe(37., site, z.field);
        d.chevron(80.);
        if example {
            d.fundus(122., z.field, site, true);
        } else if site.layer().is_some() {
            d.layers(122., site);
        } else {
            d.fundus(122., z.field, site, false);
        }
    }
    rune::canvas(d.0).size(side, side * 72. / width)
}

pub(super) fn button(z: &zoom::Ladder, w: f32, compact: bool) -> Option<El> {
    let site = z.current().site?;
    let width = if compact {
        if w < 360. { 48. } else { 70. }
    } else {
        (w - 700.).clamp(60., 342.)
    };
    let icon_w = (width - 8.).min(66.);
    let mut control = row()
        .key("eye-location")
        .role("button")
        .label("Where am I?")
        .focusable(true)
        .expanded(z.map_open)
        .size(width, if compact { 36. } else { 40. })
        .center()
        .gap(8.)
        .radius(19.)
        .fill(float_fill())
        .border(1., rim())
        .hover_fill(Color::srgb(0x302728))
        .child(diagram(z, site, false, icon_w))
        .on_press(|s: &mut AppState, tx: &mut rune::Tx| {
            s.body.zoom.map_open = !s.body.zoom.map_open;
            tx.instant();
        });
    if !compact && width >= 204. {
        let place = if z.chain().key == "scotoma" {
            format!("{} retina", z.field.retina())
        } else {
            site.name().to_owned()
        };
        control = control
            .child(
                col()
                    .gap(1.)
                    .max_w(width - 99.)
                    .child(
                        text("WHERE AM I?")
                            .font(sans(9.4, 600.).tracking(1.05))
                            .color(tint()),
                    )
                    .child(text(place).font(sans(13., 470.)).color(ink()).single_line()),
            )
            .child(
                icon(
                    if z.map_open {
                        &CHEVRON_UP
                    } else {
                        &CHEVRON_DOWN
                    },
                    13.,
                )
                .color(quiet()),
            );
    }
    Some(if compact {
        control
    } else {
        control.absolute((w - width) * 0.5 - 22., 20.)
    })
}

pub(super) fn expanded(z: &zoom::Ladder, w: f32, h: f32) -> Option<El> {
    let site = z.current().site?;
    if !z.map_open {
        return None;
    }
    let compact = w < 760.;
    let width = if compact {
        (w - 18.).min(430.)
    } else {
        (card_x(w) - rail_frame(w, h).0 - rail_frame(w, h).2 - 12.).clamp(258., 480.)
    };
    let x = if compact {
        (w - width) * 0.5
    } else {
        (rail_frame(w, h).0 + rail_frame(w, h).2 + card_x(w) - width) * 0.5
    };
    let example = z.chain().key == "scotoma";
    let title = if example {
        format!(
            "{} field → {} retina",
            z.field.field(),
            z.field.retina().to_ascii_lowercase()
        )
    } else {
        format!("In context · {}", site.name())
    };
    let labels = if example {
        ["Person", "Eye", "Retina", "Field"]
    } else {
        ["Person", "Eye", "Retina", "Layers"]
    };
    let mut captions = row().w_full().center_y();
    for label in labels {
        captions = captions.child(
            el().w((width - 20.) * 0.25)
                .center()
                .child(text(label).font(sans(11.5, 500.)).color(quiet())),
        );
    }
    let note = if example {
        format!(
            "Right eye · {}. The last two maps use the patient’s view. Gold marks corresponding points.",
            site.name()
        )
    } else if site.layer().is_some() {
        "The strip runs from inner retina above to the pigment epithelium below. Gold marks this layer.".into()
    } else if matches!(site, Site::LeftFundus | Site::RightFundus) {
        "The disc is on the nasal side. This map uses the photograph’s frontal orientation.".into()
    } else if matches!(
        site,
        Site::Nerve | Site::Chiasm | Site::Pathway | Site::Cortex
    ) {
        "Signals leave the disc through the optic nerve, cross in part and reach the back of the brain.".into()
    } else {
        "The neural retina lines the back of the globe. This orientation map stays fixed while you rotate the model.".into()
    };
    Some(
        col()
            .key("eye-location-map")
            .absolute(x, if compact { 92. } else { 69. })
            .w(width)
            .max_h(if compact {
                (h - mobile_card_height(h) - 150.).max(95.)
            } else {
                h - 94.
            })
            .padding(10.)
            .gap(5.)
            .items_center()
            .fill(Color::srgb(0x12141a).alpha(0.99))
            .radius(16.)
            .border(1., rim())
            .scroll(ScrollSpec {
                stick_bottom: false,
            })
            .on_background_press(|_: &mut AppState| {})
            .child(
                row()
                    .w_full()
                    .center_y()
                    .child(
                        text(title)
                            .font(sans(13., 540.))
                            .color(ink())
                            .grow(1.)
                            .min_w(0.)
                            .wrap(),
                    )
                    .child(btn_round(&CLOSE, "Close location map", 30., |s| {
                        s.body.zoom.map_open = false
                    })),
            )
            .child(diagram(z, site, true, width - 20.))
            .child(captions)
            .child(
                text(note)
                    .font(sans_lh(12., 430.))
                    .color(quiet())
                    .w_full()
                    .wrap(),
            ),
    )
}
