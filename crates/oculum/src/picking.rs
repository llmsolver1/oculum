//! Pick from the same frame the viewer sees. Moving the pointer must never
//! compile a second copy of the eye or cellular shader on the UI device.
pub(crate) mod shader;
use crate::state::AppState;
use rune::Tx;

#[cfg(target_arch = "wasm32")]
pub fn tick() {
    thread_local! {
        static AUDIO: Option<web_sys::AudioContext> = web_sys::AudioContext::new().ok();
    }
    AUDIO.with(|ctx| {
        let Some(ctx) = ctx else { return };
        let _ = ctx.resume();
        let Ok(buf) = ctx.create_buffer(1, 1200, 24000.0) else {
            return;
        };
        let mut samples = [0.0; 1200];
        for (i, sample) in samples.iter_mut().enumerate() {
            let t = i as f32 / 24000.;
            *sample = 0.13 * (-155. * t).exp() * ((5300. * t).sin() + 0.45 * (11700. * t).sin());
        }
        let _ = buf.copy_to_channel(&samples, 0);
        if let Ok(node) = ctx.create_buffer_source() {
            node.set_buffer(Some(&buf));
            let _ = node.connect_with_audio_node(&ctx.destination());
            let _ = node.start();
        }
    });
}
#[cfg(not(target_arch = "wasm32"))]
pub fn tick() {}

pub fn leave(s: &mut AppState) {
    s.hovered = None;
    s.cell_hovered = None;
}

pub fn request(s: &mut AppState, tx: &mut Tx, w: f32, h: f32, x: f32, y: f32, click: bool) {
    if !(0.0..w).contains(&x) || !(0.0..h).contains(&y) {
        return;
    }
    if s.micro {
        #[cfg(target_arch = "wasm32")]
        {
            let Some(id) = crate::eye::tiles::retina::pick(x / w, y / h) else {
                return;
            };
            let kind = crate::cells::cell_type(id).map(|c| c.kind);
            if !click && kind == s.cell_hovered {
                return;
            }
            s.cell_hovered = kind;
            if click {
                s.select_cell(kind);
            }
            tx.instant();
        }
        return;
    }
    #[cfg(target_arch = "wasm32")]
    let hit = {
        let Some(id) = crate::eye::tiles::pick(x / w, y / h) else {
            return;
        };
        oculum_core::STRUCTURE_IDS
            .get(id as usize)
            .and_then(|key|oculum_core::structure(key))
            .filter(|st| st.pickable && s.structure_visible(st.id))
            .map(|st| st.id)
    };
    #[cfg(not(target_arch = "wasm32"))]
    let hit = crate::eye::pick_structure(s, w / h, w, h, x, y);
    if !click && s.hovered == hit {
        return;
    }
    s.hovered = hit;
    if click {
        s.select_structure(hit);
    }
    tx.instant();
}
