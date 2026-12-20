//! Browser entry for OCULUM: a thin `wasm32` shim, mirroring how `opencode-rune/apps/web`
//! wraps the shared Rune app for the browser.

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen(start)]
pub fn start() {
    // The eye worker reuses the already compiled WebAssembly module. Only
    // the window instance owns Rune, input and the presentation surface.
    if oculum::is_window() {
        oculum::start();
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn start() {
    oculum::start();
}
