//! Uniform packing, camera presets and label projection for the procedural eye shader.

pub(crate) mod mri;
#[cfg(target_arch = "wasm32")]
pub(crate) mod tiles;
pub(crate) mod view;

use oculum_core::structures;
use oculum_optics::FrontEye;
use oculum_optics::front::{IRIS_ROOT, PARS_PLANA, PROCESS_REACH_MM, SCHWALBE_LINE, SCLERAL_SPUR};
use oculum_vision::{AuraMode, OVERLAY_WORDS, ScenarioFrame, ScenarioFrameOptions, ScenarioId, Side, frame_for_scenario};
use rune::{ElementShader, ShaderUniforms};

use crate::state::{AppState, CameraPreset, SlicePlane, pupil_radius_for_light};

pub const EYE_WGSL: &str = concat!(include_str!("eye/front.wgsl"), "\n", include_str!("eye/model.wgsl"));
pub const PREVIEW_WGSL: &str = concat!(include_str!("eye/front.wgsl"), "\n", include_str!("eye/preview.wgsl"));
const RESAMPLE_WGSL: &str = include_str!("eye/resample.wgsl");

/// Bound the number of rays independently of layout size. The enclosing
/// element keeps its native hit coordinates; only the image gets resampled.
pub fn raster_layer(shader: ElementShader, w: f32, h: f32, budget: f32) -> rune::El {
    let scale = (budget / (w*h).max(1.0)).sqrt().min(1.0);
    if scale >= 0.99 {
        return rune::el().absolute(0.,0.).size(w,h).shader(shader).cache();
    }
    let sw=(w*scale).ceil().max(1.);
    let sh=(h*scale).ceil().max(1.);
    rune::el().absolute(0.,0.).size(w,h).cache()
        .child(rune::el().absolute(0.,0.).size(sw,sh).shader(shader))
        .shader(ElementShader::new(RESAMPLE_WGSL).uniform_vec2([sw/w,sh/h]))
}

/// Half-height (mm) of the 2D section view at zoom 1 (before fitting to the centre column).
pub const SECTION_HALF_MM: f32 = 17.0;

thread_local! {
    /// [half-height mm at zoom 1, horizontal offset in q units] so the 2D section fits the
    /// visible centre column between the floating panels. Set by the Atlas stage every frame.
    static SECTION_FIT: std::cell::Cell<[f32; 2]> = const { std::cell::Cell::new([SECTION_HALF_MM, 0.0]) };
}

thread_local! {
    /// Vertical pan of the 2D section in q-units (mirrors uniform slot 34).
    pub static SECTION_PAN_Y: std::cell::Cell<f32> = const { std::cell::Cell::new(0.0) };
}

thread_local! {
    static STAGE_FIT: std::cell::Cell<[f32; 3]> = const { std::cell::Cell::new([1.6, 0.5, 0.6]) };
}

/// [aspect, centre-column centre fraction, centre-column width fraction] of the stage.
pub fn stage_fit() -> [f32; 3] {
    STAGE_FIT.with(|f| f.get())
}

/// Fit cornea through proximal optic nerve (~36 mm), with a margin on both axes.
pub fn set_section_fit(aspect: f32, col_center_frac: f32, col_width_frac: f32) {
    STAGE_FIT.with(|f| f.set([aspect, col_center_frac, col_width_frac]));
    let half = (20.0 / (aspect * col_width_frac).max(0.2)).max(SECTION_HALF_MM);
    let qoff = (col_center_frac * 2.0 - 1.0) * aspect;
    SECTION_FIT.with(|f| f.set([half, qoff]));
}
/// Offset (mm) of the section plane from the optic axis along its normal (matches eye/model.wgsl).
pub const SECTION_OFFSET_MM: f32 = 0.35;

#[derive(Clone, Copy, Debug)]
pub struct CamCfg {
    pub yaw: f32,
    pub pitch: f32,
    pub dist: f32,
    pub target: [f32; 3],
    pub view_mode: f32,
    pub fov_deg: f32,
}

pub fn camera_cfg(
    preset: CameraPreset,
    orbit_yaw: f32,
    orbit_pitch: f32,
    explode: f32,
    zoom: f32,
) -> CamCfg {
    let (by, bp, dist, target, mode, fov) = match preset {
        CameraPreset::Home => (0.35, 0.10, 58.0, [0.0, -0.20, -1.0], 0.0, 34.0),
        CameraPreset::Anterior => (0.04, 0.03, 52.0, [0.0, 0.0, 0.6], 0.0, 36.0),
        CameraPreset::Lateral => (1.42, 0.06, 56.0, [0.0, 0.0, -1.0], 0.0, 36.0),
        CameraPreset::Cutaway => (0.78, 0.22, 50.0, [0.0, 0.0, 0.0], 0.0, 36.0),
        CameraPreset::Fundus => (0.0, 0.0, 0.0, [0.0, 0.0, 0.0], 1.0, 55.0),
        // Centre the intraorbital nerve, leaving the globe and optic canal in frame.
        CameraPreset::OpticNerve => (2.52, 0.14, 90.0, [-8.0, 1.0, -17.0], 0.0, 36.0),
        // Looking down into the roof-less orbit (like a dissection plate seen from above).
        CameraPreset::Orbit => (0.42, 0.98, 118.0, [-4.0, -1.0, -11.0], 0.0, 37.0),
        // Both eyes and the whole pathway to the occipital poles (~16 cm), seen from above and
        // behind like a dissection of the brain base: anterior at the top, patient's right on the
        // right (the same orientation as the visual-field charts).
        CameraPreset::Pathway => (std::f32::consts::PI - 0.30, 1.08, 300.0, [-31.0, 14.0, -84.0], 2.0, 34.0),
        CameraPreset::Section => (0.0, 0.0, SECTION_HALF_MM, [0.0, 0.0, -5.0], 3.0, 36.0),
    };
    let zoom = zoom.clamp(0.45, 2.6);
    if mode > 2.5 {
        // 2D section: `dist` is the half-height of the view in mm; yaw rotates the cutting plane
        // about the optic axis (0 = horizontal section viewed from above).
        let fit = SECTION_FIT.with(|f| f.get());
        let _ = dist;
        return CamCfg {
            yaw: by + orbit_yaw,
            pitch: 0.0,
            dist: fit[0] / zoom,
            target: [fit[1], target[1], target[2]],
            view_mode: mode,
            fov_deg: fov,
        };
    }
    if mode > 0.5 && mode < 1.5 {
        // Inside the vitreous there is no camera distance to dolly; zoom narrows the fundus FOV.
        CamCfg {
            yaw: (by + orbit_yaw).clamp(-0.75, 0.75),
            pitch: (bp + orbit_pitch).clamp(-0.55, 0.55),
            dist,
            target,
            view_mode: mode,
            fov_deg: fov / zoom,
        }
    } else {
        // Exploding an anterior segment forward along +Z needs a wider, slightly forward-aimed view.
        // Zoom is a perspective dolly (wheel / pinch), shared by labels and picking.
        let ex = explode.clamp(0.0, 1.0);
        CamCfg {
            yaw: by + orbit_yaw,
            pitch: (bp + orbit_pitch).clamp(-1.25, 1.25),
            dist: (dist + ex * 27.0) / zoom,
            target: [target[0], target[1], target[2] + ex * 7.5],
            view_mode: mode,
            fov_deg: fov,
        }
    }
}

/// Camera for the current state. For the 2D section the plane comes from the slice controls:
/// yaw = in-plane axis angle (0 axial, pi/2 sagittal), pitch = 1 for coronal, target.y = signed
/// plane offset along the shader's plane normal.
pub fn camera_cfg_for(state: &AppState) -> CamCfg {
    if state.camera == CameraPreset::Section {
        let mut c = section_cfg_for(state);
        c.target[0] += state.pan[0];
        c
    } else {
        let mut c = camera_cfg(state.camera, state.orbit_yaw, state.orbit_pitch, state.explode, state.zoom);
        // Presets are composed at a square aspect. On portrait stages preserve the
        // horizontal field of view as well as the zoom and pan interaction scale.
        let fit = stage_fit()[0].clamp(0.35, 1.0);
        if fit < 1.0 {
            c.fov_deg = (2.0 * ((c.fov_deg.to_radians() * 0.5).tan() / fit).atan()).to_degrees();
        }
        if state.camera != CameraPreset::Fundus {
            apply_pan(&mut c, state.pan);
        }
        c
    }
}

/// Camera right / up unit vectors (matching the shader, incl. the right-eye mirror).
pub fn cam_basis(c: &CamCfg) -> ([f32; 3], [f32; 3]) {
    let dir = [c.yaw.sin() * c.pitch.cos(), c.pitch.sin(), c.yaw.cos() * c.pitch.cos()];
    let fwd = norm(scale(dir, -1.0));
    // Mirrored camera (see eye/model.wgsl): right eye shown with the correct laterality.
    let right = scale(norm(cross(fwd, [0.0, 1.0, 0.0])), -1.0);
    let up = scale(cross(right, fwd), -1.0);
    (right, up)
}

/// Shift the orbit target in the screen plane (pan), in mm.
pub fn apply_pan(c: &mut CamCfg, pan: [f32; 2]) {
    let (r, u) = cam_basis(c);
    c.target = add(c.target, add(scale(r, pan[0]), scale(u, pan[1])));
}

/// World mm per screen pixel at the orbit target (for pan drags).
pub fn mm_per_px(c: &CamCfg, stage_h: f32) -> f32 {
    2.0 * c.dist * (c.fov_deg.to_radians() * 0.5).tan() / stage_h.max(1.0)
}

/// Section-view camera for the state's slice plane / offset (also used to place labels on the
/// cut face of the 3D slicer).
pub fn section_cfg_for(state: &AppState) -> CamCfg {
    let mut cfg = camera_cfg(CameraPreset::Section, 0.0, 0.0, 0.0, state.zoom);
    {
        let (yaw, coronal, off) = match state.slice_plane {
            SlicePlane::Axial => (0.0, 0.0, state.slice_offset),
            // Shader normal for yaw = pi/2 is -X, so world x = off  <=>  shader offset = -off.
            SlicePlane::Sagittal => (std::f32::consts::FRAC_PI_2, 0.0, -state.slice_offset),
            SlicePlane::Coronal => (0.0, 1.0, state.slice_offset),
        };
        cfg.yaw = yaw;
        cfg.pitch = coronal;
        cfg.target[1] = off;
    }
    cfg
}

/// The active scenario at the present moment. The 3D eye draws its overlay and nothing else.
pub fn scenario_frame(state: &AppState) -> ScenarioFrame {
    frame_for_scenario(
        state.scenario_id,
        state.scenario_t,
        &ScenarioFrameOptions { aura_mode: state.aura_mode, side: state.aura_side, eye: Some(state.scenario_eye) },
    )
}

/// The fundus view shows a left eye with its disc on the left, the mirror image of the model.
pub fn fundus_mirrored(state: &AppState) -> bool {
    state.camera == CameraPreset::Fundus && state.scenario_eye == oculum_vision::MonocularEye::OS
}

pub fn scenario_index(id: ScenarioId) -> f32 {
    match id {
        ScenarioId::Healthy => 0.0,
        ScenarioId::Baseline => 1.0,
        ScenarioId::Vasospasm => 2.0,
        ScenarioId::MigraineAura => 3.0,
        ScenarioId::Susac => 4.0,
        ScenarioId::Vzv => 5.0,
        ScenarioId::Immune => 6.0,
        ScenarioId::Mitochondrial => 7.0,
        ScenarioId::Infectious => 8.0,
    }
}

fn struct_index(id: &str) -> i32 {
    // These are shader slots, independent of how a content author orders rows.
    oculum_core::STRUCTURE_IDS
        .iter()
        .position(|&key| key == id)
        .map_or(-1, |i| i as i32)
}

pub fn eye_shader(state: &AppState, aspect: f32, draft_kind: u8, preview:bool) -> ElementShader {
    let mut u = ShaderUniforms::new();
    for v in params(state, aspect, draft_kind) {
        u = u.f32(v);
    }
    ElementShader::new(if preview {PREVIEW_WGSL}else{EYE_WGSL}).uniforms(u)
}

/// Uniform floats of the eye shader: 36 scene values, then the packed retinal overlay.
pub const PARAMS: usize = 36 + OVERLAY_WORDS;

pub fn params(state: &AppState, aspect: f32, draft_kind: u8) -> [f32; PARAMS] {
    let draft = draft_kind > 0;
    let cfg = camera_cfg_for(state);
    let fovs = 1.0 / (cfg.fov_deg.to_radians() * 0.5).tan();
    let mut systems_mask: u32 = 0;
    for (i, v) in state.system_visible.iter().enumerate() {
        if *v {
            systems_mask |= 1 << i;
        }
    }
    let mut lo: u32 = 0;
    let mut hi: u32 = 0;
    let mut extra: u32 = 0;
    for (idx, id) in oculum_core::STRUCTURE_IDS.iter().enumerate() {
        let Some(st) = oculum_core::structure(id) else { continue; };
        let sys_ok = state.system_visible[st.system as usize];
        // The pathway parts follow their umbrella entry ("visual-pathway") as well.
        let part = matches!(st.id, "optic-chiasm" | "optic-tract" | "lgn" | "optic-radiation");
        let hidden = state.hidden.contains(&st.id) || (part && state.hidden.contains(&"visual-pathway"));
        let mut vis = sys_ok && !hidden;
        if state.isolate_active() {
            vis = state.selected == Some(st.id);
        }
        if vis {
            if idx < 14 {
                lo |= 1 << idx;
            } else if idx < 28 {
                hi |= 1 << (idx - 14);
            } else {
                extra |= 1 << (idx - 28);
            }
        }
    }
    let selected = state.selected.map_or(-1.0, |id| struct_index(id) as f32);
    let hovered = state.hovered.map_or(-1.0, |id| struct_index(id) as f32);
    // Draft mode (while moving): the shader reads quality < 0 as "draft" — fewer march steps,
    // no soft shadows/AO, no supersampling and no ray-traced pass. When still, the full-quality
    // (and, at Balanced/Cinematic, supersampled) image is rendered again.
    let section = state.camera == CameraPreset::Section;
    // quality: -1 hull draft (analytic outline), -2 lite draft (all geometry, fewer steps).
    let quality_eff = if draft { if draft_kind == 2 { -1.0 } else { -2.0 } } else { state.quality.value() };
    let ray_eff = state.ray_tracing && !draft;
    let slicer_on = state.slicer_3d && !section;
    SECTION_PAN_Y.with(|v| v.set(if section { state.pan[1] } else { 0.0 }));
    let frame = scenario_frame(state);
    let cortex = frame.cortex;
    let scene: [f32; 36] = [
        aspect.max(0.2),
        if state.scenario_playing || state.auto_rotate {state.shader_time} else {0.0},
        cfg.yaw,
        cfg.pitch,
        cfg.dist,
        cfg.target[0],
        cfg.target[1],
        cfg.target[2],
        fovs,
        cfg.view_mode,
        if section { 0.0 } else { state.cutaway },
        if section { 0.0 } else { state.explode },
        pupil_radius_for_light(state.light),
        state.accommodation,
        state.flow,
        selected,
        hovered,
        if ray_eff { 1.0 } else { 0.0 },
        quality_eff,
        systems_mask as f32,
        (lo & 0x3fff) as f32,
        (hi & 0x3fff) as f32,
        if state.isolate_active() { 1.0 } else { 0.0 },
        scenario_index(state.scenario_id),
        // 24: front of the aura on V1, mm from the foveal representation.
        cortex.map_or(0.0, |c| c.front_mm as f32),
        match state.scenario_eye {
            oculum_vision::MonocularEye::OD => 0.0,
            oculum_vision::MonocularEye::OS => 1.0,
        },
        // 26: visibility of that front, or depth of the ischaemic loss.
        cortex.map_or(0.0, |c| c.strength as f32),
        cortex.map_or(0.0, |c| if c.mode == AuraMode::Tia { 1.0 } else { 0.0 }),
        // 28: affected hemisphere, 1 left and -1 right.
        cortex.map_or(1.0, |c| if c.hemisphere == Side::Left { 1.0 } else { -1.0 }),
        // 29: visibility bits for structures 28 to 43.
        (extra & 0xffff) as f32,
        // 30: render style (0 realistic, 1 engraving, 2 textbook).
        state.style.code(),
        // 31..33: 3D slicer (mode, plane, world offset) — same plane as the 2D section.
        if slicer_on { if state.slicer_flip { -1.0 } else { 1.0 } } else { 0.0 },
        match state.slice_plane {
            SlicePlane::Axial => 0.0,
            SlicePlane::Sagittal => 1.0,
            SlicePlane::Coronal => 2.0,
        },
        state.slice_offset,
        // 34: vertical pan of the 2D section (q-units).
        if section { state.pan[1] } else { 0.0 },
        // 35: bony orbit context (Orbit preset only).
        if state.camera == CameraPreset::Orbit { 1.0 } else { 0.0 },
    ];
    let mut floats = [0.0; PARAMS];
    floats[..36].copy_from_slice(&scene);
    floats[36..].copy_from_slice(&frame.overlay(state.scenario_eye).pack());
    floats
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn add(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn scale(a: [f32; 3], k: f32) -> [f32; 3] {
    [a[0] * k, a[1] * k, a[2] * k]
}
fn norm(a: [f32; 3]) -> [f32; 3] {
    let l = dot(a, a).sqrt().max(1e-6);
    scale(a, 1.0 / l)
}
fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

pub fn project_point(cfg: &CamCfg, aspect: f32, p: [f32; 3], w: f32, h: f32) -> Option<(f32, f32)> {
    project_point_m(cfg, aspect, p, w, h, true)
}

/// Projection with an explicit camera mirror (the eye renderer mirrors, the cell renderer not).
pub fn project_point_m(cfg: &CamCfg, aspect: f32, p: [f32; 3], w: f32, h: f32, mirror: bool) -> Option<(f32, f32)> {
    if (cfg.view_mode - 1.0).abs() < 0.5 {
        // Fundus camera (inverse of eye/model.wgsl): eye at (0, 0, 3) inside the vitreous looking -Z,
        // right vector mirrored so the optic disc (nasal, -X) is on screen right.
        let fovs = 1.0 / (cfg.fov_deg.to_radians() * 0.5).tan();
        let fwd = norm([cfg.yaw.sin() * cfg.pitch.cos(), cfg.pitch.sin(), -cfg.yaw.cos() * cfg.pitch.cos()]);
        let right = scale(norm(cross(fwd, [0.0, 1.0, 0.0])), -1.0);
        let d = norm(sub(p, [0.0, 0.0, 3.0]));
        // The shader adds world Y, not a pitched camera up vector. Recover
        // forward depth in the horizontal plane, then remove its Y component.
        let z = (d[0] * fwd[0] + d[2] * fwd[2]) / (1.0 - fwd[1] * fwd[1]).max(1e-6);
        if z <= 0.05 {
            return None;
        }
        let qx = fovs * dot(d, right) / z;
        let qy = fovs * (d[1] / z - fwd[1]);
        let u = (qx / aspect + 1.0) * 0.5;
        let vv = (1.0 - qy) * 0.5;
        if !(0.0..=1.0).contains(&u) || !(0.0..=1.0).contains(&vv) {
            return None;
        }
        return Some((u * w, vv * h));
    }
    if cfg.view_mode > 2.5 {
        // Inverse of the section mapping in eye/model.wgsl:
        // p = e * (q.y * half) + (0, 0, target.z - q.x * half) + n * offset.
        let half = cfg.dist.max(0.5);
        let (qx, qy) = if cfg.pitch > 0.5 {
            // Coronal: viewed from the front, so temporal (+x) is on screen left.
            (-p[0] / half + cfg.target[0], p[1] / half)
        } else {
            let along = p[0] * cfg.yaw.cos() + p[1] * cfg.yaw.sin();
            ((cfg.target[2] - p[2]) / half + cfg.target[0], along / half)
        };
        let qy = qy + SECTION_PAN_Y.with(|v| v.get());
        let u = (qx / aspect + 1.0) * 0.5;
        let vv = (1.0 - qy) * 0.5;
        if !(-0.02..=1.02).contains(&u) || !(-0.02..=1.02).contains(&vv) {
            return None;
        }
        return Some((u * w, vv * h));
    }
    let fovs = 1.0 / (cfg.fov_deg.to_radians() * 0.5).tan();
    let dir = [
        cfg.yaw.sin() * cfg.pitch.cos(),
        cfg.pitch.sin(),
        cfg.yaw.cos() * cfg.pitch.cos(),
    ];
    let ro = add(cfg.target, scale(dir, cfg.dist));
    let fwd = norm(sub(cfg.target, ro));
    // Mirrored camera (see eye/model.wgsl): right eye shown with the correct laterality.
    let m = if mirror { -1.0 } else { 1.0 };
    let right = scale(norm(cross(fwd, [0.0, 1.0, 0.0])), m);
    let up = scale(cross(right, fwd), m);
    let v = sub(p, ro);
    let z = dot(v, fwd);
    if z <= 0.2 {
        return None;
    }
    // Inverse of the shader ray `rd = fwd * fovs + right * q.x + up * q.y` with
    // `q.x = nx * aspect`, `q.y = ny`.
    let nx = dot(v, right) * fovs / (z * aspect);
    let ny = dot(v, up) * fovs / z;
    let u = (nx + 1.0) * 0.5;
    let vv = (1.0 - ny) * 0.5;
    if !(-0.08..=1.08).contains(&u) || !(-0.08..=1.08).contains(&vv) {
        return None;
    }
    Some((u * w, vv * h))
}

/// The front of the eye as the shader draws it in this state.
pub fn front_eye(state: &AppState) -> FrontEye {
    FrontEye::of_view(f64::from(state.accommodation), f64::from(pupil_radius_for_light(state.light)))
}

/// Points (distance from the axis, z) for the labels of the parts at the front.
struct FrontLabels {
    iris: [f32; 2],
    margin_z: f32,
    lens: [f32; 2],
    process: [f32; 2],
    ciliary: [f32; 2],
    muscle: [f32; 2],
    fibre: [f32; 2],
    meshwork: [f32; 2],
    canal: [f32; 2],
}

fn front_labels(front: &FrontEye) -> FrontLabels {
    let to = |p: [f64; 2]| p.map(|v| v as f32);
    let iris = &front.iris;
    let middle = 0.5 * (iris.pupil_radius + IRIS_ROOT[0]);
    let ring = front.ring();
    let mix = |t: f64| [0, 1].map(|i| SCLERAL_SPUR[i] + t * (SCHWALBE_LINE[i] - SCLERAL_SPUR[i]));
    FrontLabels {
        iris: to([middle, iris.front_z(middle) - 0.5 * iris.thickness(middle)]),
        margin_z: (iris.margin_z + 0.1) as f32,
        lens: to([0.5 * front.lens.equator_radius, front.lens.equator_z()]),
        process: to([ring[0] - 0.6 * PROCESS_REACH_MM, ring[1]]),
        ciliary: to([ring[0] + 0.45, ring[1] + 0.12]),
        muscle: to([6.75, 8.35]),
        fibre: to(front.fibres[0].middle),
        meshwork: to(mix(0.65).map(|v| v + 0.06)),
        canal: to(mix(0.47).map(|v| v + 0.155)),
    }
}

/// Ora serrata and the middle of the pars plana.
const ORA: [f32; 2] = [10.15, 4.45];
const PLANA: [f32; 2] = [0.5 * (PARS_PLANA[0][0] + PARS_PLANA[1][0]) as f32 + 0.15, 0.5 * (PARS_PLANA[0][1] + PARS_PLANA[1][1]) as f32 + 0.15];
const SPUR: [f32; 2] = [SCLERAL_SPUR[0] as f32 + 0.06, SCLERAL_SPUR[1] as f32 + 0.02];

fn tag_points(p: [f32; 3], ex: f32) -> [f32; 3] {
    [p[0], p[1], p[2] + ex * 8.5]
}

pub fn anchor_for(id: &str, explode: f32, front: &FrontEye) -> Option<[f32; 3]> {
    let l = front_labels(front);
    // At an angle (degrees) about the axis; the cut-away opens the quarter from 0 to 90.
    let around = |[r, z]: [f32; 2], degrees: f32| {
        let (sin, cos) = degrees.to_radians().sin_cos();
        [r * cos, r * sin, z]
    };
    // Some anchors follow the exploded anterior segment so labels stay attached to their geometry.
    let p = match id {
        "sclera" => [-8.3, 6.3, 2.0],
        "cornea" => tag_points([0.0, 2.8, 12.2], explode * 1.76),
        "tear-film" => tag_points([2.0, 4.0, 12.4], explode * 2.1),
        "limbus" => [4.2, 4.2, 10.0],
        "anterior-chamber" => [2.8, 2.6, 10.7],
        "iris" => tag_points(around(l.iris, 28.0), explode),
        "pupil" => tag_points([0.0, -0.2, l.margin_z], explode),
        "lens" => tag_points([0.0, 0.0, l.lens[1]], explode * 0.54),
        "ciliary-body" => tag_points(around(l.ciliary, 96.0), explode * 0.26),
        "ciliary-processes" => tag_points(around(l.process, 120.0), explode * 0.26),
        "ciliary-muscle" => tag_points(around(l.muscle, 95.0), explode * 0.26),
        "pars-plana" => tag_points(around(PLANA, 96.0), explode * 0.26),
        "zonules" => tag_points(around(l.fibre, 97.0), explode * 0.38),
        "scleral-spur" => around(SPUR, 95.0),
        "trabecular-meshwork" => around(l.meshwork, 95.0),
        "schlemms-canal" => around(l.canal, 95.0),
        "ora-serrata" => around(ORA, 93.0),
        "aqueous" => [1.5, 2.2, 10.4],
        "vitreous" => [0.0, 1.5, 0.0],
        "retina" => [5.2, -4.5, -8.3],
        "macula" => [1.6, 0.6, -10.3],
        "fovea" => [0.0, 0.0, -10.9],
        "rpe" => [-5.6, -4.2, -8.7],
        "choroid" => [6.9, -3.2, -7.6],
        "optic-disc" => [-3.9, 0.5, -9.8],
        "optic-nerve" => [-4.9, 0.9, -17.5],
        "retinal-arteries" => [4.4, 4.2, -8.2],
        "retinal-veins" => [-1.8, 5.8, -7.8],
        "central-retinal-vessels" => [-4.3, 0.4, -13.0],
        "posterior-ciliary-arteries" => [-5.0, 2.6, -8.2],
        "vortex-veins" => [8.6, 8.4, -1.0],
        "episcleral-vessels" => [7.2, 5.2, 7.2],
        "extraocular-muscles" => [5.6, 10.6, -5.5],
        // "visual-pathway" is the umbrella entry: its parts carry the labels.
        "v1" => [-24.0, 22.6, -134.0],
        "optic-chiasm" => [-31.0, 7.4, -53.0],
        "optic-tract" => [-20.5, 9.6, -65.5],
        "lgn" => [-9.2, 15.2, -80.0],
        "optic-radiation" => [3.6, 12.6, -96.0],
        "short-ciliary-nerves" => [-3.2, 2.0, -16.0],
        "orbital-bones" => [11.2, 4.0, -9.0],
        "lacrimal-gland" => [13.0, 10.0, -0.5],
        "levator-palpebrae" => [-1.8, 13.4, -6.0],
        "ophthalmic-veins" => [-8.0, 13.6, -2.5],
        _ => return None,
    };
    Some(p)
}

/// Optic-nerve centre line (globe -> orbit -> optic canal -> chiasm); matches OC_N0..OC_N5 in
/// eye/model.wgsl.
const NERVE_PATH: [[f32; 3]; 6] = [
    [-4.07, 0.50, -10.6],
    [-5.0, 0.95, -18.0],
    [-9.2, 0.75, -25.0],
    [-13.6, 1.2, -31.0],
    [-18.0, 2.4, -39.0],
    [-26.0, 5.8, -49.0],
];

/// Optic-nerve axis (x, y) at depth z (matches `oc_nerve_axis` in eye/model.wgsl).
fn nerve_axis(z: f32) -> [f32; 2] {
    let mut a = [NERVE_PATH[0][0], NERVE_PATH[0][1]];
    for w in NERVE_PATH.windows(2) {
        let t = ((w[0][2] - z) / (w[0][2] - w[1][2])).clamp(0.0, 1.0);
        a = [a[0] + (w[1][0] - a[0]) * t, a[1] + (w[1][1] - a[1]) * t];
    }
    a
}

/// Anchor (world point) for a structure in the current 2D slice, or None when the plane does
/// not cut it. Works for every plane and offset (MRI-style scrolling).
pub fn section_anchor(id: &str, cfg: &CamCfg, front: &FrontEye) -> Option<[f32; 3]> {
    let l = front_labels(front);
    let coronal = cfg.pitch > 0.5;
    let d = cfg.target[1];
    // Axial / sagittal: in-plane axis e, normal n (shader convention), point(a, z).
    let (ex, ey) = (cfg.yaw.cos(), cfg.yaw.sin());
    let (nx, ny) = (-cfg.yaw.sin(), cfg.yaw.cos());
    let pt = |a: f32, z: f32| -> [f32; 3] { [ex * a + nx * d, ey * a + ny * d, z] };
    let polar = |r: f32, phi: f32| -> Option<[f32; 3]> {
        if d.abs() >= r - 0.3 {
            return None;
        }
        let rr = (r * r - d * d).sqrt();
        Some(pt(rr * phi.sin(), rr * phi.cos()))
    };
    let ring = |r: f32, ang: f32| -> [f32; 3] { [r * ang.cos(), r * ang.sin(), d] };
    let shell_ring = |r: f32, z_max: f32, ang: f32| -> Option<[f32; 3]> {
        if d > z_max || d.abs() >= r - 0.2 {
            return None;
        }
        Some(ring((r * r - d * d).sqrt(), ang))
    };
    let deg = |v: f32| v.to_radians();
    // A part that runs around the axis, cut on the temporal (1) or nasal (-1) side.
    let side = |[r, z]: [f32; 2], s: f32| (d.abs() < r - 0.4).then(|| pt(s * (r * r - d * d).sqrt(), z));
    let near = |[r, z]: [f32; 2], half: f32, ang: f32| ((d - z).abs() < half).then(|| ring(r, deg(ang)));
    let lens_r = front.lens.equator_radius as f32;
    let cornea_z = |r: f32| (front.cornea_z(f64::from(r), true) as f32, front.cornea_z(f64::from(r), false) as f32);
    if coronal {
        return match id {
            "sclera" => shell_ring(11.62, 9.6, deg(40.0)),
            "choroid" => shell_ring(11.26, 7.4, deg(140.0)),
            "rpe" => shell_ring(11.11, 7.4, deg(205.0)),
            "retina" => shell_ring(11.02, 7.4, deg(320.0)),
            "vitreous" => (d < 5.0 && d > -10.0).then(|| ring(2.5, deg(250.0))),
            "lens" => {
                let inside = |r: f64| (front.lens.surface_z(r, false)..front.lens.surface_z(r, true)).contains(&f64::from(d));
                let r = (0..40).map(|i| f64::from(i) * 0.1).take_while(|&r| inside(r)).last()?;
                Some(ring(r as f32 * 0.55, deg(120.0)))
            }
            "ciliary-body" => near(l.ciliary, 0.25, 300.0),
            "ciliary-processes" => near(l.process, 0.12, 330.0),
            "ciliary-muscle" => near(l.muscle, 0.4, 20.0),
            "pars-plana" => near(PLANA, 0.15, 340.0),
            "ora-serrata" => near(ORA, 0.2, 20.0),
            "scleral-spur" => near(SPUR, 0.06, 40.0),
            "trabecular-meshwork" => near(l.meshwork, 0.12, 60.0),
            "schlemms-canal" => near(l.canal, 0.08, 80.0),
            "zonules" => near(l.fibre, 0.1, 250.0),
            "iris" => near(l.iris, 0.18, 200.0),
            "pupil" => ((d - l.margin_z).abs() < 0.1).then(|| ring(0.0, 0.0)),
            "cornea" => (d > 9.7).then(|| (0..62).map(|i| i as f32 * 0.1).find(|&r| cornea_z(r).1 < d && d < cornea_z(r).0)).flatten().map(|r| ring(r, deg(60.0))),
            "aqueous" | "anterior-chamber" => (d > 9.4 && d < 11.8).then(|| ring(1.4, deg(300.0))),
            "limbus" => ((d - 10.08).abs() < 0.3).then(|| ring(5.9, deg(150.0))),
            "extraocular-muscles" => (d > -26.0 && d < 9.0).then(|| {
                let r = if d.abs() < 11.0 { (12.45f32 * 12.45 - d * d).sqrt() } else { 3.6 + (d + 26.0) * 0.32 };
                [0.0, r.max(3.4), d]
            }),
            "optic-nerve" => (d < -11.7 && d > -27.0).then(|| {
                let c = nerve_axis(d);
                [c[0] + 1.0, c[1] + 0.6, d]
            }),
            "optic-disc" => ((d + 10.9).abs() < 0.4).then(|| [-4.0, 0.5, d]),
            "macula" => (d < -10.3 && d > -11.0).then(|| [1.4, 0.6, d]),
            "fovea" => (d < -10.8 && d > -11.05).then(|| [0.0, 0.0, d]),
            "short-ciliary-nerves" => (d > -22.0 && d < -11.0).then(|| [-7.4, 0.4, d]),
            _ => None,
        };
    }
    match id {
        "sclera" => polar(11.62, deg(122.0)),
        "retina" => polar(11.02, deg(147.0)),
        "rpe" => polar(11.11, deg(-147.0)),
        "choroid" => polar(11.26, deg(-125.0)),
        "macula" => (d.abs() < 1.8).then(|| pt(1.6, -10.85)),
        "fovea" => (d.abs() < 0.7).then(|| pt(0.0, -11.0)),
        "vitreous" => (d.abs() < 9.0).then(|| pt(2.5, -1.0)),
        "lens" => (d.abs() < lens_r - 0.4).then(|| pt(-0.5 * (lens_r * lens_r - d * d).sqrt(), l.lens[1])),
        "pupil" => (d.abs() < 1.0).then(|| pt(0.0, l.margin_z)),
        "iris" => side(l.iris, -1.0),
        "ciliary-body" => side(l.ciliary, 1.0),
        "ciliary-processes" => side(l.process, -1.0),
        "ciliary-muscle" => side(l.muscle, -1.0),
        "pars-plana" => side(PLANA, -1.0),
        "ora-serrata" => side(ORA, 1.0),
        "scleral-spur" => side(SPUR, 1.0),
        "trabecular-meshwork" => side(l.meshwork, -1.0),
        "schlemms-canal" => side(l.canal, 1.0),
        "zonules" => side(l.fibre, -1.0),
        "limbus" => (d.abs() < 5.7).then(|| pt((5.9f32 * 5.9 - d * d).max(0.0).sqrt(), 10.08)),
        "cornea" => (d.abs() < 4.5).then(|| pt(3.5, cornea_z(3.5f32.hypot(d)).0)),
        "tear-film" => (d.abs() < 5.0).then(|| pt(1.6, cornea_z(1.6f32.hypot(d)).0 + 0.1)),
        "anterior-chamber" => (d.abs() < 3.5).then(|| pt(-1.6, 10.6)),
        "aqueous" => (d.abs() < 3.5).then(|| pt(2.4, 10.3)),
        "extraocular-muscles" => (d.abs() < 4.0).then(|| pt((12.42f32 * 12.42 - d * d).sqrt(), -0.4)),
        "optic-disc" | "optic-nerve" => {
            let z = if id == "optic-disc" { -10.4 } else { -20.0 };
            let c = nerve_axis(z);
            let dist = c[0] * nx + c[1] * ny - d;
            let lim = if id == "optic-disc" { 0.8 } else { 1.4 };
            (dist.abs() < lim).then(|| pt(c[0] * ex + c[1] * ey, z))
        }
        "short-ciliary-nerves" => ((0.35 * ny + (-8.1) * nx - d).abs() < 1.2 && cfg.yaw.abs() < 0.1).then(|| pt(-8.1, -17.0)),
        _ => None,
    }
}

/// Anchor on the retina for the fundus camera (fundus coordinates in mm, fovea at the origin,
/// disc centre at (-4.07, 0.50), temporal = +X), lifted onto the retinal sphere.
pub fn fundus_anchor(id: &str) -> Option<[f32; 3]> {
    let (x, y): (f32, f32) = match id {
        "fovea" => (0.0, 0.0),
        "macula" => (1.7, 1.2),
        "optic-disc" => (-4.07, 1.25),
        "central-retinal-vessels" => (-4.12, 0.55),
        "retinal-arteries" => (3.0, -2.95),
        "retinal-veins" => (5.0, 3.30),
        "retina" => (6.4, -5.2),
        "choroid" => (-7.2, -5.6),
        "rpe" => (-6.6, 4.8),
        _ => return None,
    };
    let r = 10.94_f32;
    Some([x, y, -(r * r - x * x - y * y).max(0.0).sqrt()])
}

/// Anchor for labels / picking in the current view (3D anchor or 2D slice anchor).
pub fn view_anchor(id: &str, cfg: &CamCfg, explode: f32, front: &FrontEye) -> Option<[f32; 3]> {
    if (cfg.view_mode - 1.0).abs() < 0.5 {
        return fundus_anchor(id);
    }
    if cfg.view_mode > 2.5 {
        section_anchor(id, cfg, front)
    } else if (cfg.view_mode - 2.0).abs() < 0.5 && id == "optic-nerve" {
        // Pathway view: label the nerve where it leaves the optic canal.
        Some([-16.0, 3.4, -35.0])
    } else {
        anchor_for(id, explode, front)
    }
}

/// Flat fill colour used for a structure in the 2D section (mirrors `oc_slice_fill`).
pub fn section_color(id: &str) -> Option<u32> {
    Some(match id {
        "sclera" => 0xeeebe0,
        "cornea" | "tear-film" => 0xb3d4e6,
        "limbus" => 0xa8a8ad,
        "iris" => 0x784d29,
        "pupil" => 0x1d2430,
        "lens" => 0xbdd1f0,
        "ciliary-body" => 0x8c3833,
        "zonules" => 0x9ea3b3,
        "scleral-spur" => 0xfcf7e6,
        "trabecular-meshwork" => 0xcc9e5c,
        "schlemms-canal" => 0x3d85c7,
        "ciliary-muscle" => 0xd1574f,
        "ciliary-processes" => 0xf5a88f,
        "ora-serrata" => 0xe69e33,
        "pars-plana" => 0xe09980,
        "anterior-chamber" | "aqueous" => 0xc7e3f7,
        "vitreous" => 0xdbebf2,
        "retina" => 0xed856b,
        "macula" => 0xf5cc52,
        "fovea" => 0xe69e26,
        "rpe" => 0x4d2e1f,
        "choroid" => 0x9e2426,
        "optic-disc" | "optic-nerve" => 0xf7db80,
        "extraocular-muscles" => 0xd6615c,
        "short-ciliary-nerves" => 0xfae566,
        _ => return None,
    })
}

/// Anchor used for click-picking — same rules as the labels: with the 3D slicer prefer the cut
/// face, skip structures on the removed side, and in ordinary 3D views skip anchors facing away.
/// Structures drawn only with the bony orbit (Orbit preset).
pub fn orbit_only(id: &str) -> bool {
    matches!(id, "orbital-bones" | "lacrimal-gland" | "levator-palpebrae" | "ophthalmic-veins")
}

fn pick_anchor(state: &AppState, cfg: &CamCfg, front: &FrontEye, id: &str) -> Option<[f32; 3]> {
    if orbit_only(id) && state.camera != CameraPreset::Orbit {
        return None;
    }
    let section = cfg.view_mode > 2.5;
    let fundus = (cfg.view_mode - 1.0).abs() < 0.5;
    let pathway = (cfg.view_mode - 2.0).abs() < 0.5;
    if state.slicer_3d && !section && !fundus {
        if let Some(a) = section_anchor(id, &section_cfg_for(state), front) {
            return Some(a);
        }
    }
    let a = view_anchor(id, cfg, state.explode, front)?;
    if section || fundus || pathway {
        return Some(a);
    }
    if state.slicer_3d {
        let c = match state.slice_plane {
            SlicePlane::Axial => a[1],
            SlicePlane::Sagittal => a[0],
            SlicePlane::Coronal => a[2],
        };
        if (c - state.slice_offset) * if state.slicer_flip { -1.0 } else { 1.0 } > 0.0 {
            return None;
        }
    }
    let dir = [cfg.yaw.sin() * cfg.pitch.cos(), cfg.pitch.sin(), cfg.yaw.cos() * cfg.pitch.cos()];
    let l = dot(a, a).sqrt().max(1e-3);
    if dot(a, dir) / l < -0.05 && state.selected != Some(id_static(id)?) {
        return None;
    }
    Some(a)
}

fn id_static(id: &str) -> Option<&'static str> {
    structures().iter().find(|s| s.id == id).map(|s| s.id)
}

/// Pick the visible structure whose projected anchor is closest to the click.
pub fn pick_structure(state: &AppState, aspect: f32, w: f32, h: f32, x: f32, y: f32) -> Option<&'static str> {
    let cfg = camera_cfg_for(state);
    let front = front_eye(state);
    let mut best: Option<(&'static str, f32)> = None;
    for st in structures() {
        if !st.pickable || !state.structure_visible(st.id) {
            continue;
        }
        let Some(anchor) = pick_anchor(state, &cfg, &front, st.id) else { continue };
        let Some((px, py)) = project_point(&cfg, aspect, anchor, w, h) else { continue };
        let px = if fundus_mirrored(state) { w - px } else { px };
        let d = (px - x).hypot(py - y);
        if d < 30.0 && best.is_none_or(|(_, bd)| d < bd) {
            best = Some((st.id, d));
        }
    }
    best.map(|(id, _)| id)
}

#[cfg(test)]
mod tests;
