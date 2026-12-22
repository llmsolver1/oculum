//! Case teaching films. A single seekable clock drives the camera, tissue and
//! perceived field. The independent timeline never edits the student's atlas.
use crate::{
    body, cells, eye, soft,
    state::{AppState, CameraPreset, Mode, VisionScene},
    theme::*,
};
use oculum_core::library::patient_case_analysis;
use oculum_vision::{ScenarioFrameOptions, ScenarioId, frame_for_scenario};
use rune::{
    Cx, El, ElementShader, LineCap, ScrollSpec, ShaderSpec, ShaderStatus, ShaderUniforms, Shape,
    Tx, canvas, col, el, row,
};
use std::{cell::Cell, time::Duration};

const CHAPTER: f32 = 8.0;
pub const DURATION: f32 = 4.0 * CHAPTER;
const DETAIL: &str = include_str!("simulation.wgsl");

#[derive(Clone, Copy, PartialEq)]
#[repr(u8)] // Shader mechanism IDs in simulation.wgsl.
enum Mechanism {
    Embolus,
    Spasm,
    Outer,
    Pamm,
    Occipital,
    Zoster,
    Aura,
}
use Mechanism::*;
struct Film {
    id: &'static str,
    title: &'static str,
    tier: &'static str,
    mechanism: Mechanism,
    captions: [&'static str; 4],
}
const FILMS: &[Film] = &[
    Film {
        id: "amaurosis-fugax",
        title: "Retinal embolism",
        tier: "Urgent exclusion · candidate",
        mechanism: Embolus,
        captions: [
            "Follow the central retinal artery from the disc. A small embolus from an upstream artery or the heart can lodge in a retinal branch.",
            "The pale embolus lodges in a retinal branch. Watch the red cells downstream slow and stop as the blockage cuts off flow.",
            "Less oxygen means less ATP for ion pumps. Inner retinal signalling can fail before the cells die. Prompt reperfusion may restore function.",
            "One possible outcome: a dark patch in one eye clears as flow returns. Persistent blockage can cause retinal infarction. Shimmer alone does not establish this mechanism.",
        ],
    },
    Film {
        id: "retinal-vasospasm",
        title: "Retinal vasospasm",
        tier: "Candidate · diagnosis of exclusion",
        mechanism: Spasm,
        captions: [
            "Find the lower retinal arcade. Reduced flow here can disturb the upper visual field of the same eye.",
            "Smooth muscle contracts in the vessel wall. The opening narrows without a clot, reducing flow. The wall then relaxes.",
            "The oxygen overlay shows a temporary fall in inner retinal supply and recovery. No permanent tissue loss is assumed in this example.",
            "A temporary grey patch fades. A shimmer at the edge is a hypothesis, not proof of spasm. Exclude embolic and inflammatory causes first.",
        ],
    },
    Film {
        id: "azoor",
        title: "Outer retinopathy · AZOOR",
        tier: "Candidate · photopsia and fixed loss",
        mechanism: Outer,
        captions: [
            "The fundus can appear nearly normal despite dysfunction around the optic disc. The next view magnifies the photoreceptors.",
            "Rod and cone outer segments contain the light-sensitive discs. In this example their integrity deteriorates in a spreading zone.",
            "A 2D section shows shorter outer segments and patchy receptor loss. Outer retinal injury may cause photopsias even when routine imaging is unrevealing.",
            "An illustrative enlarged blind spot persists after flicker subsides. Compare the field with targeted OCT, autofluorescence and functional testing.",
        ],
    },
    Film {
        id: "pamm",
        title: "PAMM · middle retinal injury",
        tier: "Possible explanation for a fixed spot",
        mechanism: Pamm,
        captions: [
            "A small paracentral defect can arise from middle retinal ischaemia. PAMM describes an OCT pattern, not a single underlying disease.",
            "Watch flow slow in the deep capillary plexus. Nearby bipolar and horizontal cells receive less oxygen. The cause of low flow is unknown.",
            "The middle retinal layer is injured. Acute inner nuclear layer hyperreflectivity on OCT may later give way to focal thinning.",
            "A small paracentral spot may remain. Normal scans through the symptomatic sites would weigh against repeated infarcts.",
        ],
    },
    Film {
        id: "occipital-tia",
        title: "Occipital ischaemia",
        tier: "Emergency · half-field loss",
        mechanism: Occipital,
        captions: [
            "Both eyes send the right half of the visual field to the left hemisphere. The side shown is an example, not a known detail of the case.",
            "An embolus is one way blood supply to the left visual cortex could stop. Both eyes may still receive and transmit light normally.",
            "Darkening represents loss of cortical response. The defect respects the vertical midline because one hemisphere processes the opposite half-field.",
            "The same side is missing through either eye. Loss was noticed on waking; duration and recovery are unknown. Treat as possible stroke, even if it clears.",
        ],
    },
    Film {
        id: "vzv-vasculopathy",
        title: "VZV vasculopathy",
        tier: "Urgent exclusion · after meningitis",
        mechanism: Zoster,
        captions: [
            "After varicella-zoster infection, cerebral arteries may become inflamed. This is a separate possibility for the later half-field event.",
            "Inflammation and wall remodelling can narrow the lumen and favour thrombosis. The diagram shows one possible arterial lesion.",
            "If occipital perfusion fails, visual cortex can be injured. A history of meningitis alone does not establish cerebral vasculopathy.",
            "A homonymous deficit could follow. This does not account for the entire history: the earlier episodes predated meningitis.",
        ],
    },
    Film {
        id: "migraine-aura-typical",
        title: "Migraine aura",
        tier: "Comparator · spreading symptoms",
        mechanism: Aura,
        captions: [
            "Follow the pathways to the occipital cortex. A cortical event can be mistaken for a problem in one eye.",
            "A spreading depolarisation moves across visual cortex. The bright band marks the leading edge and the darker area represents suppression behind it.",
            "The wave advances across the cortical map. Central vision occupies more cortex per degree, so the apparent border can speed up toward the periphery.",
            "A shimmering arc expands in the same hemifield of both eyes and recovers behind the front. A sudden negative half-field loss still requires emergency assessment.",
        ],
    },
];

#[derive(Default)]
pub struct Player {
    entering: Cell<bool>,
    film: usize,
    pub elapsed: f32,
    pub playing: bool,
    ready: Cell<bool>,
    covered: Cell<bool>,
    failed: Cell<bool>,
    fast: bool,
}
impl Player {
    pub fn enter(&mut self){
        self.ready.set(false);
        self.failed.set(false);
        self.covered.set(false);
        self.entering.set(true);
        self.playing=self.elapsed<DURATION;
    }
    fn chapter(&self) -> usize {
        ((self.elapsed / CHAPTER) as usize).min(3)
    }
    fn seek(&mut self, time: f32) {
        let old = self.chapter();
        self.elapsed = time.clamp(0.0, DURATION);
        if self.chapter() != old {
            self.ready.set(false);
        }
        if self.elapsed >= DURATION {
            self.playing = false;
        }
    }
    pub fn toggle(&mut self) {
        if self.elapsed >= DURATION {
            self.seek(0.0);
        }
        self.playing = !self.playing;
    }
}
pub fn poll(s: &mut AppState, dt: f32, tx: &mut Tx) -> bool {
    let p = &mut s.simulation;
    if s.help_open || p.covered.get() || p.failed.get() || (!p.playing && p.ready.get()) {
        return false;
    }
    if p.playing && p.ready.get() {
        p.seek(p.elapsed + dt * if p.fast { 2.0 } else { 1.0 });
    }
    tx.wake_after(Duration::from_millis(if p.ready.get() { 33 } else { 40 }));
    true
}

pub fn transport(s: &AppState, w: f32) -> El {
    let p = &s.simulation;
    // On phones the app footer already provides Play/Pause and navigation.
    let mobile = w < 860.;
    let mut bar = row()
        .h(FOOTER_H)
        .w(w)
        .px(if mobile { 6. } else { 14. })
        .center_y()
        .gap(if mobile { 6. } else { 9. })
        .fill(PANEL);
    if !mobile {
        bar = bar.child(
            button(
                if p.elapsed >= DURATION {
                    "Replay"
                } else if p.playing {
                    "Pause"
                } else {
                    "Play"
                },
                true,
                |s| s.simulation.toggle(),
            )
            .w(74.0),
        );
    }
    bar = bar
        .child(
            button("Restart", false, |s| {
                s.simulation.seek(0.0);
                s.simulation.playing = true;
            })
            .w(60.)
            .h(34.),
        )
        .child(slider(
            "case-film",
            if mobile { "Seek" } else { "Teaching timeline" },
            p.elapsed,
            0.0,
            DURATION,
            format!("{:.1} / {DURATION:.0} s", p.elapsed),
            w - if mobile { 128. } else { 330. },
            |s| s.simulation.elapsed,
            |s, t| {
                s.simulation.playing = false;
                s.simulation.seek(t);
            },
        ))
        .child(
            button(if p.fast { "2×" } else { "1×" }, false, |s| {
                s.simulation.fast = !s.simulation.fast
            })
            .w(44.)
            .h(34.)
            .label("Toggle playback speed"),
        );
    if mobile {
        bar
    } else {
        bar.child(button("Patient case", false, |s| s.set_mode(Mode::Case)))
    }
}

fn choose(s: &AppState, m: &Metrics) -> El {
    let mut list=col().w_full().grow(1.0).min_h(0.0).scroll(ScrollSpec{stick_bottom:false})
        .padding(12.0).gap(8.0)
        .child(eyebrow("THE PATIENT · MECHANISM UNKNOWN"))
        .child(note("Exclude vascular causes first. Sudden loss needs emergency assessment even if it clears.", RED))
        .child(para("These are hypotheses. The reported one-eye pattern is unconfirmed.",10.2,PANEL_TEXT));
    for (i, f) in FILMS.iter().enumerate() {
        if i == 0 || i == 4 {
            list = list.child(block_title(if i == 0 {
                "SHIMMER & FIXED SPOTS"
            } else {
                "HALF-FIELD EVENT"
            }));
        }
        list = list.child(crate::cells::view::list_row(
            f.title,
            f.tier,
            if matches!(f.mechanism, Embolus | Occipital | Zoster) {
                RED
            } else {
                GOLD
            },
            s.simulation.film == i,
            move |s| {
                s.simulation.film = i;
                s.phone_sheet = 0;
                s.simulation.seek(0.0);
                s.simulation.playing = true;
                if s.sound {
                    crate::picking::tick();
                }
            },
        ));
    }
    list = list.child(rule_line()).child(body::system_picker(&s.body));
    flat_panel(
        m.left_x(),
        8.,
        m.left_w,
        m.panel_h(),
        "SIMULATION",
        None,
        None,
        list,
    )
}

fn reasoning(f: &Film, m: &Metrics) -> El {
    let Some(cause) = patient_case_analysis().ranked.iter().find(|c| c.condition_id == f.id) else {
        return el();
    };
    let mut c=col().key(f.id).w_full().grow(1.).min_h(0.).scroll(ScrollSpec{stick_bottom:false}).padding(13.).gap(10.)
        .child(note("New or recurrent sudden visual loss requires emergency stroke and eye assessment, even if it clears.",RED))
        .child(eyebrow("WHY CONSIDER IT?"));
    for item in cause.supports {
        c = c.child(bullet(item.to_string(), GREEN));
    }
    c = c.child(eyebrow("WHAT WEIGHS AGAINST IT?"));
    for item in cause.against {
        c = c.child(bullet(item.to_string(), GOLD));
    }
    c = c
        .child(eyebrow("WHAT COULD DISTINGUISH IT?"))
        .child(para(cause.best_next_test, 10.5, PANEL_TEXT))
        .child(button("Open differential", false, |s| {
            s.set_mode(Mode::Decision)
        }));
    flat_panel(
        m.right_x(),
        8.,
        m.right_w,
        m.panel_h(),
        "CASE EVIDENCE",
        None,
        None,
        c,
    )
}

fn uniforms(values: &[f32]) -> ShaderUniforms {
    values.iter().fold(ShaderUniforms::new(), |u, &x| u.f32(x))
}

// The field views compare the same scene through each eye, in patient coordinates.
fn field_note(kind: Mechanism, t: f32) -> &'static str {
    match kind {
        Aura if t > 0.94 => "Both fields · arc has passed",
        Aura => "Both fields · spreading arc",
        _ if t < 0.05 => "Fixate the centre of each view",
        Occipital | Zoster => "Both eyes · right half missing",
        Embolus | Spasm if t > 0.95 => "Right eye · patch has cleared",
        Embolus | Spasm if t > 0.62 => "Right eye · patch fading",
        Embolus | Spasm => "Right eye · upper field dims",
        Outer => "Right eye · enlarged blind spot",
        Pamm => "Right eye · paracentral spot",
    }
}

// Read the overlays without implying a measured oxygen value or a known side.
fn legend(kind: Mechanism, step: usize) -> &'static str {
    match (step, kind) {
        (0, Occipital | Zoster | Aura) => "Left cortex maps the right visual field",
        (0, _) => "Right retina · example eye",
        (1, Aura) => "Gold: wave front · dark: suppression",
        (1, Outer) => "Light enters from the vitreous side",
        (1, _) => "Blood flows from left to right",
        (2, Aura) => "Central to peripheral visual map",
        (2, Occipital | Zoster) => "Dark cortex: reduced response",
        (2, Outer) => "Section · shortened outer segments",
        (2, _) => "Oxygen · violet: lower · green: higher",
        _ => "",
    }
}

// Each anatomical shot has one moving annotation, projected with the render camera.
struct Shot {
    params: [f32; eye::PARAMS],
    source: &'static str,
    shader: ElementShader,
    /// The values of `simulation.wgsl`.
    detail: [f32; 5],
    label: &'static str,
    point: Option<(f32, f32)>,
}
fn shot(s: &AppState, w: f32, h: f32) -> Shot {
    let player = &s.simulation;
    let film = &FILMS[player.film];
    let kind = film.mechanism;
    let phase = player.chapter();
    let t = (player.elapsed / CHAPTER - phase as f32).clamp(0., 1.);
    let ease = t * t * (3. - 2. * t);
    let aspect = w / h;
    let brain = matches!(kind, Occipital | Zoster | Aura);
    if phase == 0 || (phase == 2 && brain) {
        let zoom = if phase == 2 {
            1.2 + 0.9 * ease
        } else if brain {
            0.87 + 0.13 * ease
        } else {
            0.94 + 0.55 * ease
        };
        let mut cfg = eye::camera_cfg(
            if brain {
                CameraPreset::Pathway
            } else {
                CameraPreset::Fundus
            },
            if brain {
                0.24 * ease
            } else if kind == Outer {
                -0.12 - 0.16 * ease
            } else {
                -0.14 * ease
            },
            if brain || kind == Outer {
                0.0
            } else {
                -0.09 * ease
            },
            0.,
            zoom * aspect.clamp(0.65, 1.),
        );
        if phase == 2 {
            cfg.target = [-31., 20., -126.];
        }
        let mut u = [0.; eye::PARAMS];
        u[..10].copy_from_slice(&[
            aspect,
            player.elapsed,
            cfg.yaw,
            cfg.pitch,
            cfg.dist,
            cfg.target[0],
            cfg.target[1],
            cfg.target[2],
            1. / (cfg.fov_deg.to_radians() * 0.5).tan(),
            cfg.view_mode,
        ]);
        u[12] = 2.;
        u[14] = 1.;
        u[15] = -1.;
        u[16] = -1.;
        u[19..22].copy_from_slice(&[63., 16383., 16383.]);
        u[29] = 16383.;
        // The chapter runs through 22 minutes of the same aura as the Vision Lab.
        let aura = frame_for_scenario(ScenarioId::MigraineAura, f64::from(t) * 1320., &ScenarioFrameOptions::default());
        let front = aura.cortex.map_or(0., |c| c.front_mm as f32);
        if phase == 2 {
            u[23] = eye::scenario_index(ScenarioId::MigraineAura);
            u[24] = front;
            u[26] = if kind == Aura { aura.cortex.map_or(0., |c| c.strength as f32) } else { (t * 5.).min(1.) };
            u[27] = if kind == Aura { 0. } else { 1. };
            u[28] = 1.;
        }
        let (point, label) = if phase == 2 && kind == Aura {
            // The unfolded V1 map of oc_v1_sd: 83 mm along 34 mm of model.
            (
                [-35., 22., -149. + 34. * front.min(83.) / 83.],
                if front < 83. {
                    "Advancing wave"
                } else {
                    "Peripheral map"
                },
            )
        } else if phase == 2 {
            ([-38., 22., -134.], "Reduced response")
        } else if brain {
            ([-38., 22., -134.], "Left visual cortex")
        } else if kind == Pamm {
            ([-1.2, -0.8, -10.8], "Near the fovea")
        } else if kind == Outer {
            ([-4.07, 0.5, -10.14], "Optic disc")
        } else {
            ([-2.59, -1.87, -10.46], "Inferior arcade")
        };
        Shot {
            params:u,
            source: eye::EYE_WGSL,
            detail: [0.; 5],
            shader: ElementShader::new(eye::EYE_WGSL).uniforms(uniforms(&u)),
            label,
            point: eye::project_point(&cfg, aspect, point, w, h),
        }
    } else if phase == 2 || (kind == Outer && phase == 1) {
        let section = phase == 2 && matches!(kind, Outer | Pamm);
        let (stress, cell, label) = match kind {
            Outer if section => (11., 6, "Outer segment layer"),
            Outer => (11., 6, "Rod outer segments"),
            Pamm => (10., 13, "Bipolar cell layer"),
            _ => (2., 15, "Ganglion cells"),
        };
        let severity = match kind {
            Outer => {
                if section {
                    0.46 + 0.44 * ease
                } else {
                    0.46 * ease
                }
            }
            Pamm => ease,
            _ => 0.39 * (std::f32::consts::PI * t).sin().max(0.),
        };
        // Film tissue has no atlas detachment gap, irrespective of atlas settings.
        let [a, d, z] = cells::cell_type(cell).unwrap().anchor;
        let anchor = [85. - d, a, z];
        // Integrate over the chapter so seeking and playback have identical flow.
        let mut blood = cells::Circulation::default();
        for n in 0..48 {
            let x = (n as f32 + 0.5) * t / 48.;
            let sev = if kind == Pamm {
                x * x * (3. - 2. * x)
            } else {
                0.39 * (std::f32::consts::PI * x).sin()
            };
            blood.advance(f64::from(t * CHAPTER / 48.), stress as usize, sev);
        }
        let half = (176. / aspect).max(75.);
        let cfg = eye::CamCfg {
            yaw: 0.36 - 0.58 * ease,
            pitch: 0.1 + 0.14 * ease,
            dist: (430. - 65. * ease) / aspect.min(1.1),
            target: [anchor[0] * 0.55, 0., -5.],
            view_mode: 0.,
            fov_deg: 34.,
        };
        let u = [
            aspect,
            player.elapsed,
            cfg.yaw,
            cfg.pitch,
            if section { half } else { cfg.dist },
            cfg.target[0],
            0.,
            -5.,
            1. / 17_f32.to_radians().tan(),
            if section { 1. } else { 0. },
            stress,
            severity,
            if kind == Outer { 0. } else { 1. },
            0.,
            cell as f32,
            -1.,
            0.,
            0.,
            0.,
            blood.travel[0] as f32,
            blood.travel[1] as f32,
            blood.travel[2] as f32,
        ];
        let point = if section {
            Some((
                w * 0.5 + anchor[0] * h / (2. * half),
                h * 0.5 - anchor[1] * h / (2. * half),
            ))
        } else {
            eye::project_point_m(&cfg, aspect, anchor, w, h, false)
        };
        Shot {
            params:{let mut p=[0.; eye::PARAMS];p[..u.len()].copy_from_slice(&u);p},
            source: cells::CELLS_WGSL,
            detail: [0.; 5],
            shader: ElementShader::new(cells::CELLS_WGSL).uniforms(uniforms(&u)),
            label,
            point,
        }
    } else {
        let lodged = (t / 0.43).min(1.);
        let x = match kind {
            Aura => 0.12 + 0.76 * t,
            Embolus | Occipital => 0.06 + 0.44 * lodged,
            _ => 0.5,
        };
        let detail = [aspect, t, kind as u8 as f32, phase as f32, x];
        let shader = ElementShader::new(DETAIL)
            .texture(&s.caches.scene_base[VisionScene::Night.idx()])
            .uniforms(uniforms(&detail));
        let label = match kind {
            _ if phase == 3 => field_note(kind, t),
            Spasm if t < 0.10 => "Arterial wall",
            Spasm if t < 0.68 => "Wall contracts",
            Spasm => "Wall relaxes",
            Zoster if t < 0.25 => "Arterial wall",
            Zoster => "Inflamed wall",
            Aura => "Wave front",
            Pamm if t < 0.25 => "Deep capillary",
            Pamm => "Slowing flow",
            _ if lodged < 1. => "Moving embolus",
            _ => "Lodged embolus",
        };
        Shot {
            params:[0.; eye::PARAMS],
            source: DETAIL,
            shader,
            detail,
            label,
            point: (phase == 1).then_some((
                w * x,
                h * if matches!(kind, Spasm | Zoster) {
                    0.29
                } else {
                    0.5
                },
            )),
        }
    }
}

pub fn panels(s: &AppState, cx: &mut Cx<AppState>, m: &Metrics) -> (El, El, El) {
    let p = &s.simulation;
    let f = &FILMS[p.film];
    let step = p.chapter();
    let w = m.center_w;
    let mobile = m.w < 860.;
    let compact = w < 480.;
    let chrome = if compact { 253. } else { 208. } + if mobile { 52. } else { 0. };
    let h = (m.main_h - chrome).clamp(150., w * 1.35);
    let scene = shot(s, w, h);
    let entering=p.entering.replace(false);
    if entering {cx.wake_at_unix(cx.unix_ms()+16);}
    let (rendered,status)=if entering {
        (el(),ShaderStatus::Pending)
    }else if cfg!(target_arch="wasm32") && scene.source!=DETAIL {
        #[cfg(target_arch="wasm32")]
        {eye::tiles::playback::surface(p.film*4+step,scene.params,scene.source==cells::CELLS_WGSL,p.playing,w,h)}
        #[cfg(not(target_arch="wasm32"))]
        {unreachable!()}
    }else if soft::on() {
        let night=&s.caches.scene_base[VisionScene::Night.idx()];
        let v=scene.detail;
        (soft::layer(cx,soft::Slot::Simulation,(night.signature(),v.map(f32::to_bits)),[w,h],600_000.,
            || soft::simulation(soft::Texture::new(night),v)),ShaderStatus::Ready)
    }else{
        let status=cx.shader_status(&ShaderSpec::new(scene.source));
        (eye::raster_layer(scene.shader,w,h,f32::INFINITY),status)
    };
    p.covered.set(mobile && s.phone_sheet != 0);
    p.failed.set(status == ShaderStatus::Failed);
    p.ready.set(status == ShaderStatus::Ready);
    let mut image = el()
        .size(w, h)
        .min_h(h)
        .fill(STAGE)
        .radius(15.)
        .clip_rounded(15.)
        .child(rendered.key("case-shot"));
    if !p.ready.get() {
        image = image.child(
            row()
                .absolute(0., h * 0.45)
                .w(w)
                .justify_center()
                .child(txt(
                    if status == ShaderStatus::Failed {
                        "View unavailable · choose another chapter"
                    } else {
                        "Preparing this view…"
                    },
                    12.,
                    600.,
                    GOLD,
                )),
        );
        if !p.failed.get(){
            let width=(w-32.).min(196.);
            let offset=(width-48.)*(s.clock as f32*1.6%2.-1.).abs();
            image=image.child(el().key("simulation-loading").absolute((w-width)*0.5,h*0.45+28.)
                .size(width,5.).radius(3.).fill(BORDER_HI)
                .child(el().absolute(offset,0.).size(48.,5.).radius(3.).fill(GOLD)));
        }
    } else if step == 3 {
        for (x, name) in [(0.25, "Left eye"), (0.75, "Right eye")] {
            image = image.child(
                el().absolute(w * x - 37., 6.)
                    .size(74., 22.)
                    .center()
                    .radius(8.)
                    .fill(BG.alpha(0.9))
                    .child(txt(name, 10.5, 650., TEXT)),
            );
        }
    } else if let Some((x, y)) = scene.point {
        let r = 9. + 3. * (p.elapsed * 4.).sin();
        let end = if x > w * 0.5 { 10. } else { w - 148. };
        let top = if y < 62. { h - 64. } else { 10. };
        let edge = if y < 62. { top } else { top + 28. };
        let line = Shape::new()
            .line(
                [x, y],
                [end + 69., edge],
                3.5,
                LineCap::Round,
                BG.alpha(0.85),
            )
            .line([x, y], [end + 69., edge], 1.5, LineCap::Round, GOLD)
            .rounded_rect([x - r, y - r, 2. * r, 2. * r], r, GOLD.alpha(0.34))
            .rounded_rect([x - 3., y - 3., 6., 6.], 3., GOLD);
        image = image.child(canvas(line).absolute(0., 0.).size(w, h)).child(
            el().absolute(end, top)
                .w(138.)
                .h(28.)
                .center()
                .fill(BG.alpha(0.93))
                .radius(9.)
                .child(txt(scene.label, 10.5, 650., GOLD)),
        );
    }
    if p.ready.get() {
        let key = if step == 3 {
            scene.label
        } else {
            legend(f.mechanism, step)
        };
        image = image.child(
            el().absolute(0., h - 28.)
                .size(w, 28.)
                .center()
                .fill(BG.alpha(0.93))
                .child(txt(key, 10.5, 600., TEXT)),
        );
    }
    let mut chapters = row().gap(4.).w_full();
    let names = if compact {
        ["1 Site", "2 Cause", "3 Signal", "4 Field"]
    } else {
        [
            "1 · Site",
            "2 · Mechanism",
            "3 · Tissue response",
            "4 · Visual field",
        ]
    };
    for (i, title) in names.iter().enumerate() {
        chapters = chapters.child(
            button(*title, i == step, move |s| {
                s.simulation.seek(i as f32 * CHAPTER)
            })
            .w((w - 12.) / 4.)
            .h(if mobile { 36. } else { 30. }),
        );
    }
    let mut content = col()
        .absolute(m.center_x, 6.)
        .w(w)
        .h(m.main_h - 12.)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .gap(6.)
        .child(eyebrow("HYPOTHESIS · TIME COMPRESSED"))
        .child(section_title(f.title))
        .child(chapters)
        .child(image);
    if mobile {
        content = content.child(transport(s, w));
    }
    let stage = el().w_full().h_full().fill(BG).child(scrollable(
        "simulation-chapter".into(),content.child(
            col()
                .w_full()
                .gap(6.)
                .padding(9.)
                .radius(12.)
                .fill(PANEL)
                .child(eyebrow(if step == 3 {
                    "EXAMPLE ONLY · SIDE ILLUSTRATIVE"
                } else {
                    f.tier
                }))
                .child(para(f.captions[step], 11.6, TEXT))
                .child(para(
                    if compact {"Sudden vision loss? Seek emergency care now."}
                    else {"Sudden loss, even if brief: emergency stroke and eye assessment."},
                    10.5,
                    RED,
                )),
        ),
    ));
    (choose(s, m), stage, reasoning(f, m))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_film_has_case_evidence() {
        let ranked = patient_case_analysis().ranked;
        for film in FILMS {
            assert!(ranked.iter().any(|cause| cause.condition_id == film.id), "{}", film.id);
        }
    }

    #[test]
    fn anatomical_markers_stay_in_frame_when_seeking() {
        let mut state = AppState::new();
        for (i, film) in FILMS.iter().enumerate() {
            state.simulation.film = i;
            for (w, h) in [(308., 415.), (820., 150.), (650., 520.)] {
                for tick in (0..96).rev() {
                    let time = tick as f32 * 0.25;
                    state.simulation.seek(time);
                    let point = shot(&state, w, h).point;
                    assert!(
                        point.is_some_and(|(x, y)| (0.0..w).contains(&x) && (0.0..h).contains(&y)),
                        "{} at {time}s, {w}×{h}: {point:?}",
                        film.id
                    );
                }
            }
        }
    }
}
