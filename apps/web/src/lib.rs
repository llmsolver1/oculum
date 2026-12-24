//! Browser entry for OCULUM: a thin `wasm32` shim around the app.

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen(start)]
pub fn start() {
    // Workers use the same module and call their own functions. Only the window runs the app.
    if oculum::is_window() {
        oculum::start();
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn start() {
    oculum::start();
}
