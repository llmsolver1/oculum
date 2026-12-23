//! Runs the start of the interface in a worker before the window does. The browser compiles each
//! WebAssembly function when it is first called, and the start calls thousands: about 1.1 s of CPU
//! time in one piece. Compiled code belongs to the module, which all threads of the page share,
//! so the window then finds it ready. Nothing else is kept from here.
use crate::{shell::SheetKind, state::AppState};
use rune::{
    Env, Runtime,
    render::cpu_boot::{CpuPainter, Scene, Target},
};
use std::cell::{Cell, RefCell};
use wasm_bindgen::prelude::wasm_bindgen;

thread_local! {
    static ON: Cell<bool> = const { Cell::new(false) };
    static RUN: RefCell<Option<Run>> = const { RefCell::new(None) };
}

/// This is the rehearsal: no workers and no downloads.
pub fn on() -> bool {
    ON.get()
}

struct Run {
    rt: Runtime<AppState>,
    painter: Option<CpuPainter>,
    size: (u32, u32),
}
impl Run {
    fn frame(&mut self) {
        self.rt.frame(1. / 60.);
        let Some(painter) = &mut self.painter else { return };
        painter.fill_masks(&mut self.rt.text.atlas);
        let (w, h) = self.size;
        let mut pixels = vec![0; (w * h * 4) as usize];
        let scene = Scene::new(&self.rt.instances, &self.rt.text.atlas, &self.rt.images, (w, h), [0.; 4]).lcd(false);
        let _ = painter.paint(&scene, &mut Target::new(&mut pixels, w, h));
    }
}

/// One step of the rehearsal. The window needs step 0 before it starts; the others are what a
/// reader is likely to open first. `false`: there are no more.
#[wasm_bindgen]
pub fn warm_up(step: u32, width: f32, height: f32, scale: f32, cpu: bool) -> bool {
    ON.set(true);
    RUN.with_borrow_mut(|run| {
        let run = run.get_or_insert_with(|| Run {
            rt: crate::app().headless_runtime((width, height), Env::new(true, scale)),
            painter: cpu.then(|| CpuPainter::new(1)),
            size: ((width * scale) as u32, (height * scale) as u32),
        });
        let s = &mut run.rt.state;
        match step {
            0 => run.frame(),
            1 => s.ui.sheet = Some(SheetKind::More),
            2 => s.ui.sheet = Some(SheetKind::Search),
            3 => {
                s.ui.sheet = None;
                if let Some(system) = crate::body::atlas_system_index("cardiovascular") {
                    crate::body::atlas_open_system(s, system);
                }
            }
            _ => return false,
        }
        run.frame();
        run.frame();
        true
    })
}
