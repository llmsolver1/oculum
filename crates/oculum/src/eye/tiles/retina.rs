//! Cells has its own queue. Blood circulation changes time, not camera
//! resolution. Never use an old 3D frame for a new histology plate.
use super::*;
#[derive(Default)]
struct Retina {
    warm: Option<(Scene, u32, u32)>,
    view: View,
    busy: bool,
    failed: bool,
    primed: bool,
    start_at: f64,
    waiting: bool,
}
thread_local! {static STATE: RefCell<Retina> = RefCell::new(Retina::default());}

fn render(scene: Scene, w: u32, h: u32) {
    worker::submit(Frame {
        scene,
        quality: Quality::Cells,
        w,
        h,
        rgba: Vec::new(),
        started: 0.,
        strip: 65536.,
    });
}
pub(super) fn plan(s: &AppState, m: &crate::theme::Metrics, dpi: f32) {
    if s.cell_2d || s.cell_stress != 0 {
        return;
    }
    let (aspect, _) = crate::cells::view::fit_stage(s, m);
    let mut params = [0.; 36];
    params[..22].copy_from_slice(&crate::cells::params(s, aspect, false));
    let scene = Scene {
        camera: CameraPreset::Home,
        params,
        w: m.w.ceil() as u32,
        h: m.main_h.ceil() as u32,
    };
    let scale = dpi
        .clamp(1., 2.)
        .min((3_000_000. / (m.w * m.main_h)).sqrt());
    STATE.with_borrow_mut(|r| {
        r.warm = Some((
            scene,
            (m.w * scale).ceil() as u32,
            (m.main_h * scale).ceil() as u32,
        ))
    });
}
pub(super) fn busy()->bool { STATE.with_borrow(|r| r.busy) }
pub(super) fn prepare() {
    STATE.with_borrow_mut(|r| {
        if r.primed || r.busy || r.failed || playback::busy(RETINA) {
            return;
        }
        if let Some((scene, w, h)) = r.warm {
            r.busy = true;
            r.primed = true;
            render(scene, w, h);
        }
    });
}
// Illustration and H&E share a camera and geometry. Keep the existing
// image and its picking plane mounted until the new palette arrives.
fn same_view(a: Scene, b: Scene) -> bool {
    a.camera == b.camera
        && a.w == b.w
        && a.h == b.h
        && a.params[10] == b.params[10]
        && a.params[12] == b.params[12]
}
fn compatible(a: Scene, b: Scene) -> bool {
    same_view(a, b) && (a.camera != CameraPreset::Section || a.params[18] == b.params[18])
}
pub(crate) fn pick(x: f32, y: f32) -> Option<i32> {
    STATE.with_borrow(|r| {
        if r.waiting {
            return None;
        }
        let f = r.view.frame.as_ref()?;
        let col = ((x * f.w as f32) as u32).min(f.w - 1);
        let row = ((y * f.h as f32) as u32).min(f.h - 1);
        Some(i32::from(f.rgba[((row * f.w + col) * 4 + 3) as usize]) - 1)
    })
}
pub(crate) fn ready() -> bool {
    STATE.with_borrow(|r| !r.waiting && r.view.frame.is_some())
}
pub(crate) fn surface(
    s: &AppState,
    cx: &mut Cx<AppState>,
    w: f32,
    h: f32,
    aspect: f32,
    draft: bool,
    budget: f32,
) -> (El, ShaderStatus) {
    let flat = crate::cells::two_d(s);
    let mut params = [0.; 36];
    params[..22].copy_from_slice(&crate::cells::params(s, aspect, draft));
    let hover = params[15] as i32;
    params[15] = -1.;
    let moving = s.pointer_drag || s.auto_rotate || s.interact_until > 0.;
    if s.cell_playing && !moving {
        params[13] = 0.;
    }
    let camera = if flat {
        CameraPreset::Section
    } else {
        CameraPreset::Home
    };
    let scene = Scene {
        camera,
        params,
        w: w.ceil() as u32,
        h: h.ceil() as u32,
    };
    let dpi = cx.env().scale.clamp(1., 2.);
    let scale = if !moving && (flat || !s.cell_playing) {
        dpi.min((3_000_000. / (w * h)).sqrt())
    } else if !flat && !moving && s.cell_playing {
        // Keep retinal layers spatially resolved when only circulation moves.
        // Camera motion alone permits the smaller interactive budgets.
        dpi.min((1_000_000. / (w * h)).sqrt())
    } else {
        dpi * ((budget.min(2_400_000. / (dpi * dpi)) / (w * h))
            .sqrt()
            .min(1.))
    };
    let (rw, rh) = (
        (w * scale).ceil().max(1.) as u32,
        (h * scale).ceil().max(1.) as u32,
    );
    STATE.with_borrow_mut(|r| {
        let now = crate::perf::now();
        if r.view.requested.is_none_or(|old| !same_view(old, scene)) {
            // Present the selected tab and the loading ring first.
            r.start_at = now + 40.;
        }
        r.view.requested = Some(scene);
        let current = r
            .view
            .frame
            .as_ref()
            .is_some_and(|f| f.scene == scene && f.w == rw && f.h == rh);
        r.waiting = r
            .view
            .frame
            .as_ref()
            .is_none_or(|f| !same_view(f.scene, scene));
        if !current && !r.busy && !r.failed && !playback::busy(RETINA) && now >= r.start_at {
            r.busy = true;
            r.primed = true;
            render(scene, rw, rh);
        }
        if r.busy || r.waiting {
            cx.wake_at_unix(cx.unix_ms() + 16);
        }
        let layer = el().absolute(0., 0.).size(w, h);
        if r.failed {
            (layer, ShaderStatus::Failed)
        } else if r.waiting {
            (layer, ShaderStatus::Pending)
        } else {
            if hover != r.view.hover {
                r.view.present(hover);
            }
            (layer.pixels(&r.view.image), ShaderStatus::Ready)
        }
    })
}

pub(super) fn poll(active: bool, tx: &mut Tx) -> bool {
    STATE.with_borrow_mut(|r| {
        if !active {
            r.view.requested = None;
        }
        if !r.busy {
            return active && r.waiting && !r.failed;
        }
        let Some(result) = READY.with(|q| q[RETINA].take()) else {
            tx.wake_after(Duration::from_millis(if active { 16 } else { 150 }));
            return active && r.waiting;
        };
        r.busy = false;
        let warm = r.warm.take();
        match result {
            Ok(Some(f)) if !active && warm.is_some_and(|(scene, _, _)| scene == f.scene) => {
                r.view.frame = Some(f);
                r.view.present(-1);
                r.waiting = false;
            }
            Ok(Some(f)) if active && r.view.requested.is_some_and(|s| compatible(s, f.scene)) => {
                crate::perf::mark("cells-worker", crate::perf::now() - f.started);
                r.view.frame = Some(f);
                r.view.present(r.view.hover);
                r.waiting = false;
            }
            Err(message) => {
                r.failed = true;
                web_sys::console::error_1(&message.into());
            }
            _ => {}
        }
        active
    })
}
