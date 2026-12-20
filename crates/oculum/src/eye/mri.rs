//! MR-Eye population averages, right orbit, 1 mm isotropic.
pub(crate) mod cache;
mod stage;
mod volume;

use crate::{body, state::AppState, theme::*};
use rune::{Color, El, Pixels, ScrollSpec, Tx, col, el, row};
use std::rc::Rc;
pub(crate) use volume::Volume;
use volume::{AXES, Point};

const PLANES: [&str; 3] = ["Axial", "Coronal", "Sagittal"];
pub(crate) const TISSUES: [(&str, u32); 10] = [
    ("Unlabelled", 0),
    ("Lens", 0xffe379),
    ("Globe", 0x418cff),
    ("Optic nerve", 0xffb335),
    ("Intraconal fat", 0x34ad91),
    ("Extraconal fat", 0xbfc787),
    ("Lateral rectus", 0xf56464),
    ("Medial rectus", 0xdb66db),
    ("Inferior rectus", 0xf39b86),
    ("Superior rectus", 0x89d7ff),
];

const GUIDE: [&str; 10] = [
    "This voxel is outside the nine consensus labels. Unlabelled regions can still contain anatomy.",
    "The lens focuses light on the retina. Look for its curved profile just behind the iris in the front of the globe.",
    "The globe is the eyeball. Compare its rounded outline across planes and follow the optic nerve from its back.",
    "The optic nerve carries retinal signals toward the brain. Follow it posteriorly through the fat inside the muscle cone.",
    "Fat inside the cone of rectus muscles cushions the optic nerve. In coronal view, find the nerve within this compartment.",
    "Fat outside the muscle cone separates the rectus muscles from the orbital walls. Compare it with intraconal fat in coronal view.",
    "On the temporal side, the lateral rectus turns the eye away from the nose. The abducens nerve (VI) supplies it.",
    "On the nasal side, the medial rectus turns the eye toward the nose. The oculomotor nerve (III) supplies it.",
    "Below the globe, the inferior rectus mainly lowers the eye. It also turns it inward and rotates its upper pole outward.",
    "Above the globe, the superior rectus mainly raises the eye. It also turns it inward and rotates its upper pole inward.",
];

pub struct Study {
    female: bool,
    isolated: usize,
    pending: Option<Rc<cache::Asset<Volume>>>,
    viewer: Option<Viewer>,
}

impl Study {
    fn load(&mut self) {
        let asset = Volume::request(self.female);
        let Some(volume) = asset.ready() else {
            self.pending = Some(asset);
            return;
        };
        self.pending = None;
        if let Some(viewer) = &mut self.viewer {
            viewer.female = self.female;
            viewer.volume = volume;
            viewer.centre();
        } else {
            self.viewer = Some(Viewer::new(self.female, self.isolated, volume));
        }
    }
}

struct Viewer {
    female: bool,
    volume: Rc<Volume>,
    plane: usize,
    cursor: Point,
    isolated: usize,
    opacity: f32,
    labels: bool,
    crosshair: bool,
    level: f32,
    width: f32,
    images: [Pixels; 3],
}

impl Viewer {
    fn new(female: bool, isolated: usize, volume: Rc<Volume>) -> Self {
        let mut r = Self {
            female,
            volume,
            plane: 0,
            cursor: [0; 3],
            isolated,
            opacity: 0.53,
            labels: true,
            crosshair: true,
            level: 127.5,
            width: 255.,
            images: std::array::from_fn(|_| Pixels::new()),
        };
        r.centre();
        r
    }

    fn slice(&self, plane: usize) -> usize {
        self.cursor[AXES[plane][2]]
    }

    fn set_slice(&mut self, plane: usize, n: f32) {
        let axis = AXES[plane][2];
        let next = (n.round() as usize).min(self.volume.dims[axis] - 1);
        if self.cursor[axis] != next {
            self.cursor[axis] = next;
            self.render(plane);
        }
    }

    fn centre(&mut self) {
        let target = if self.isolated == 0 { 2 } else { self.isolated };
        self.cursor = self.volume.focus(self.plane, target);
        self.refresh();
    }

    fn refresh(&self) {
        for plane in 0..3 {
            self.render(plane);
        }
    }

    fn render(&self, plane: usize) {
        let [w, h, _] = self.volume.size(plane);
        let mut rgba = Vec::with_capacity(w * h * 4);
        for y in 0..h {
            for x in 0..w {
                let p = self.volume.point(plane, x, y, self.slice(plane));
                let (raw, id) = self.volume.sample(p);
                let grey =
                    (127.5 + (raw as f32 - self.level) * (255. / self.width)).clamp(0., 255.);
                let alpha = if self.labels && id != 0 && (self.isolated == 0 || self.isolated == id)
                {
                    self.opacity
                } else {
                    0.
                };
                for shift in [16, 8, 0] {
                    let channel = ((TISSUES[id].1 >> shift) & 255) as f32;
                    rgba.push((grey + (channel - grey) * alpha).round() as u8);
                }
                rgba.push(255);
            }
        }
        self.images[plane].set(w as u32, h as u32, rgba);
    }
}

pub fn open(s: &mut AppState) {
    open_group(s, false);
}

pub fn open_group(s: &mut AppState, female: bool) {
    open_tissue(s, female, 0);
}

/// IDs match the last component of the MR-{group}-{id} surface catalogue.
pub fn open_tissue(s: &mut AppState, female: bool, id: usize) {
    body::open_eye(s);
    let mut study = Study {
        female,
        isolated: if id < TISSUES.len() { id } else { 0 },
        pending: None,
        viewer: None,
    };
    study.load();
    s.mri = Some(study);
    s.right_open = true;
    s.phone_sheet = 0;
}

fn edit(s: &mut AppState) -> &mut Viewer {
    s.mri.as_mut().unwrap().viewer.as_mut().unwrap()
}

fn viewer(s: &AppState) -> &Viewer {
    s.mri.as_ref().unwrap().viewer.as_ref().unwrap()
}

fn sidebar() -> El {
    col()
        .w_full()
        .grow(1.)
        .min_h(0.)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .padding(12.)
        .gap(9.)
}

fn explore(s: &AppState, r: &Viewer, m: &Metrics) -> El {
    let female = r.female;
    let mut left = sidebar()
        .child(eyebrow("MR-EYE  /  RIGHT ORBIT"))
        .child(section_title("T1 population atlas"));
    for (group, title) in [
        (false, "Male · 594 subjects"),
        (true, "Female · 616 subjects"),
    ] {
        left = left.child(
            button(title, female == group, move |s| {
                let r = s.mri.as_mut().unwrap();
                if group != r.female {
                    r.female = group;
                    r.load();
                }
                s.phone_sheet = 0;
            })
            .h(33.),
        );
    }
    let [x, y, z] = r.volume.dims;
    let width = m.left_w - 32.;
    let study_note = format!(
        "{x} × {y} × {z} · 1 mm voxels. Each template averages many scans. It does not show an individual patient."
    );
    let display_note = "Narrow the window to increase contrast. Signal is normalized separately for each template.";
    left.child(para(study_note, 10.5, PANEL_TEXT))
        .child(rule_line())
        .child(block_title("DISPLAY"))
        .child(slider(
            "mr-opacity",
            "Label opacity",
            r.opacity,
            0.,
            1.,
            format!("{:.0}%", 100. * r.opacity),
            width,
            |s| viewer(s).opacity,
            |s, x| {
                let r = edit(s);
                r.opacity = x;
                r.labels = true;
                r.refresh();
            },
        ))
        .child(slider(
            "mr-level",
            "Window centre",
            r.level,
            0.,
            255.,
            format!("{:.0}", r.level),
            width,
            |s| viewer(s).level,
            |s, x| {
                let r = edit(s);
                r.level = x;
                r.refresh();
            },
        ))
        .child(slider(
            "mr-width",
            "Window width",
            r.width,
            16.,
            510.,
            format!("{:.0}", r.width),
            width,
            |s| viewer(s).width,
            |s, x| {
                let r = edit(s);
                r.width = x;
                r.refresh();
            },
        ))
        .child(note(display_note, MUTED))
        .child(
            button("Crosshairs", r.crosshair, |s| {
                let r = edit(s);
                r.crosshair = !r.crosshair;
            })
            .h(30.),
        )
        .child(
            button("Reset display", false, |s| {
                let r = edit(s);
                r.level = 127.5;
                r.width = 255.;
                r.opacity = 0.53;
                r.labels = true;
                r.isolated = 0;
                r.crosshair = true;
                r.refresh();
            })
            .h(30.),
        )
        .child(rule_line())
        .child(
            button("3D MRI surfaces", false, move |s| {
                body::mri_model(s, female)
            })
            .h(32.),
        )
        .child(button("Eye anatomy", false, |s| {
            s.phone_sheet = 0;
            body::open_eye(s);
        }))
        .child(button("3D connections", false, |s| body::connections(s, 0)))
        .child(body::system_picker(&s.body))
}

fn legend(r: &Viewer) -> El {
    let (signal, id) = r.volume.sample(r.cursor);
    let [x, y, z] = r.cursor.map(|v| v + 1);
    let index_note = "Choose a label to isolate it and jump to its largest section. Ranges give first and last slices; filled dots mark labels on this slice.";
    let mut list = sidebar()
        .child(eyebrow("SELECTED VOXEL"))
        .child(section_title(TISSUES[id].0))
        .child(para(GUIDE[id], 10.7, PANEL_TEXT))
        .child(metric_row(
            "Voxel · R / A / S",
            format!("{x} / {y} / {z}"),
            TEXT,
        ))
        .child(metric_row(
            "T1 signal · normalized",
            format!("{signal} / 255"),
            TEXT,
        ))
        .child(rule_line())
        .child(block_title(format!("{} slice index", PLANES[r.plane])))
        .child(note(index_note, MUTED))
        .child(
            button("Show all labels", r.isolated == 0 && r.labels, |s| {
                let r = edit(s);
                r.isolated = 0;
                r.labels = true;
                r.opacity = r.opacity.max(0.1);
                r.refresh();
                s.phone_sheet = 0;
            })
            .h(32.),
        );
    for (i, &(name, color)) in TISSUES.iter().enumerate().skip(1) {
        let (lo, hi) = r.volume.range(r.plane, i);
        let area = r.volume.area(r.plane, r.slice(r.plane), i);
        let active = r.isolated == i;
        let c = Color::srgb(color);
        list = list.child(
            row()
                .w_full()
                .h(35.)
                .px(8.)
                .gap(7.)
                .center_y()
                .radius(9.)
                .role("button")
                .focusable(true)
                .label(format!(
                    "{name}, slices {} to {}, {area} voxels here",
                    lo + 1,
                    hi + 1
                ))
                .fill(if active { ACCENT_DIM } else { CARD })
                .hover_fill(CARD_HI)
                .border(1., if active { ACCENT } else { BORDER })
                .child(
                    el().size(11., 11.)
                        .radius(6.)
                        .border(1., c)
                        .fill(if area > 0 { c } else { INSET }),
                )
                .child(txt(name, 10.5, 600., TEXT).grow(1.))
                .child(txt(format!("{}–{}", lo + 1, hi + 1), 10., 550., MUTED))
                .on_press(move |s: &mut AppState| {
                    let r = edit(s);
                    r.isolated = i;
                    r.labels = true;
                    r.opacity = r.opacity.max(0.1);
                    r.centre();
                    s.phone_sheet = 0;
                }),
        );
    }
    let credit = "Barranco et al. · CHUV / UNIL and CIBM. Normalized T1 averages with maximum-probability labels. Fine layers, small vessels and muscle insertions cannot be resolved reliably at this scale.";
    list.child(rule_line())
        .child(eyebrow("MR-EYE v1.0 · CC BY 4.0"))
        .child(para(credit, 10.3, PANEL_TEXT))
        .child(
            txt("Dataset and methods ↗", 10.8, 600., GOLD)
                .role("button")
                .focusable(true)
                .py(7.)
                .on_press(|_: &mut AppState, tx: &mut Tx| {
                    let _ = tx.open_url("https://zenodo.org/records/13325371");
                }),
        )
}

pub fn panels(s: &AppState, study: &Study, m: &Metrics) -> (El, El, El) {
    if let Some(asset) = &study.pending {
        let panel = asset.loading(
            if study.female {
                "female orbital MRI"
            } else {
                "male orbital MRI"
            },
            |s| {
                if let Some(study) = &mut s.mri {
                    study.load();
                }
            },
            body::open_eye,
        );
        return (el(), panel, el());
    }
    let r = viewer(s);
    let phone = m.w < 860.;
    let close = || phone.then(|| button("Done", true, |s| s.phone_sheet = 0));
    let left = if m.left_open {
        flat_panel(
            m.left_x(),
            8.,
            m.left_w,
            m.panel_h(),
            "MRI SETTINGS",
            close(),
            (!phone).then_some(true),
            explore(s, r, m),
        )
    } else {
        panel_rail(m.left_rail_x(), 8., "Settings", true)
    };
    let right = if m.right_open {
        flat_panel(
            m.right_x(),
            8.,
            m.right_w,
            m.panel_h(),
            "TISSUE INDEX",
            close(),
            (!phone).then_some(false),
            legend(r),
        )
    } else {
        panel_rail(m.right_rail_x(), 8., "Index", false)
    };
    (left, stage::viewer(r, m), right)
}
