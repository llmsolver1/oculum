//! Everything the window downloads. The current view's files come first (`open`), then what the
//! reader is likely to open next, and the full offline copy only when asked for.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))] // Only the browser runs the queue.
mod queue;
#[cfg(target_arch = "wasm32")]
mod run;

pub use queue::{CopyState, Need, Progress};
#[cfg(target_arch = "wasm32")]
pub use queue::Outcome;
#[cfg(target_arch = "wasm32")]
pub use run::{Kind, add, open, plan, progress};

/// State and progress of the offline copy.
pub struct Copy {
    pub state: CopyState,
    pub progress: Progress,
    /// A copy was made with an earlier version, and files have changed since.
    pub outdated: bool,
    /// The browser agreed not to clear the copy by itself. `None`: not asked.
    pub lasting: Option<bool>,
    /// The browser can keep files for this site.
    pub possible: bool,
}

pub fn copy() -> Copy {
    #[cfg(target_arch = "wasm32")]
    return run::copy();
    #[cfg(not(target_arch = "wasm32"))]
    Copy { state: CopyState::None, progress: Progress::default(), outdated: false, lasting: None, possible: false }
}

/// Start or continue the offline copy. Only from a press by the reader.
pub fn start_copy() {
    #[cfg(target_arch = "wasm32")]
    run::start_copy();
}

pub fn cancel_copy() {
    #[cfg(target_arch = "wasm32")]
    run::cancel_copy();
}
